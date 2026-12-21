"""Standalone per-run HTTPS CONNECT credential-injecting inference broker.

Runs inside a capability-free container using only the Python standard library.
Binds only to the worker-facing internal network interface, allows only CONNECT
to explicitly allowlisted Factory inference hosts on port 443, terminates TLS
with an ephemeral per-run certificate, requires the verified per-run session
token before dialing or writing upstream, swaps it for the upstream
FACTORY_API_KEY, connects upstream with verified TLS, and redacts any reflected
upstream key.
"""

import hmac
import os
from pathlib import Path
import select
import signal
import socket
import socketserver
import ssl
import sys
import threading
import time


MAX_HEADER_BYTES = 65536
MAX_HEADERS = 128
MAX_BODY_BYTES = 64 * 1024 * 1024
PRE_AUTH_TIMEOUT = 5.0
IO_TIMEOUT = 120.0
UPSTREAM_CONNECT_TIMEOUT = 30.0
UPSTREAM_PORT = 443
MAX_CONCURRENT_CONNS = 32
CHUNK_SLICE_BYTES = 65536
AUTH_HEADERS = frozenset({"authorization", "x-api-key", "x-factory-api-key"})
HOP_BY_HOP = frozenset({"proxy-connection", "proxy-authorization"})


class ProtocolError(ValueError):
    """Malformed or disallowed HTTP/1.1 framing."""

    def __init__(self, status, reason):
        super().__init__(reason)
        self.status = status


class StreamRedactor:
    """Length-preserving streaming redactor that catches secrets split across reads."""

    def __init__(self, secret):
        self.secret = secret.encode("utf-8") if isinstance(secret, str) else secret
        self.mask = b"*" * len(self.secret)
        self.pending = b""

    def feed(self, chunk):
        if not self.secret:
            return chunk
        data = self.pending + chunk
        self.pending = b""
        if self.secret in data:
            data = data.replace(self.secret, self.mask)
        # Hold back only the shortest suffix that is a real prefix of self.secret.
        max_keep = min(len(data), len(self.secret) - 1)
        for length in range(max_keep, 0, -1):
            if self.secret.startswith(data[-length:]):
                self.pending = data[-length:]
                return data[:-length]
        return data

    def flush(self):
        out = self.pending
        self.pending = b""
        return out


class BufferedReader:
    """Minimal CRLF-aware reader over a raw or TLS socket."""

    def __init__(self, sock):
        self.sock = sock
        self.buf = bytearray()

    def _fill(self, limit=CHUNK_SLICE_BYTES):
        chunk = self.sock.recv(limit)
        if not chunk:
            return False
        self.buf.extend(chunk)
        return True

    def read_line(self, max_len=MAX_HEADER_BYTES):
        while True:
            idx = self.buf.find(b"\r\n")
            if idx != -1:
                if idx + 2 > max_len:
                    raise ProtocolError(400, "Line too long")
                line = bytes(self.buf[:idx])
                del self.buf[:idx + 2]
                return line
            if len(self.buf) >= max_len:
                raise ProtocolError(400, "Line too long")
            if not self._fill():
                if self.buf:
                    raise ProtocolError(400, "Unexpected EOF in headers")
                return None

    def read_crlf(self):
        while len(self.buf) < 2:
            if not self._fill(4096):
                raise ProtocolError(400, "Unexpected EOF in body")
        out = bytes(self.buf[:2])
        del self.buf[:2]
        if out != b"\r\n":
            raise ProtocolError(400, "Malformed chunk terminator")

    def read_some(self, limit):
        if self.buf:
            out = bytes(self.buf[:limit])
            del self.buf[:limit]
            return out
        return self.sock.recv(limit)

    def try_fill_nonblocking(self):
        """Drain TLS control records (e.g. TLS 1.3 NewSessionTicket) and buffer ready app data."""
        if self.buf:
            return "data"
        saved_timeout = self.sock.gettimeout()
        self.sock.settimeout(0.0)
        try:
            return "data" if self._fill() else "eof"
        except (ssl.SSLWantReadError, ssl.SSLWantWriteError, BlockingIOError):
            return "empty"
        finally:
            self.sock.settimeout(saved_timeout)


def _has_prohibited_ctl(raw, allow_tab=False):
    for byte in raw:
        if byte == 0x7F or (byte < 0x20 and not (allow_tab and byte == 0x09)):
            return True
    return False


def read_http_head(reader):
    """Read start-line and headers; return None on clean EOF before start-line."""
    start = reader.read_line()
    if start is None:
        return None
    if _has_prohibited_ctl(start):
        raise ProtocolError(400, "Invalid start line")
    total = len(start) + 2
    headers = []
    while True:
        try:
            line = reader.read_line(MAX_HEADER_BYTES - total)
        except ProtocolError as err:
            if str(err) == "Line too long":
                raise ProtocolError(431, "Header fields too large") from None
            raise
        if line is None:
            raise ProtocolError(400, "Unexpected EOF in headers")
        total += len(line) + 2
        if not line:
            break
        if len(headers) >= MAX_HEADERS or b":" not in line:
            raise ProtocolError(400, "Malformed header")
        name_raw, value_raw = line.split(b":", 1)
        if _has_prohibited_ctl(name_raw) or _has_prohibited_ctl(value_raw, allow_tab=True):
            raise ProtocolError(400, "Malformed header")
        name = name_raw.decode("latin-1")
        if not name or any(ch.isspace() for ch in name):
            raise ProtocolError(400, "Malformed header name")
        headers.append((name, value_raw.decode("latin-1").strip(" \t")))
    return start.decode("latin-1"), headers


def parse_ascii_decimal(raw, max_digits, reason):
    """Parse a bounded ASCII base-10 integer before calling int()."""
    if not raw or len(raw) > max_digits or not raw.isascii() or not raw.isdigit():
        raise ProtocolError(400, reason)
    return int(raw)


def parse_connect_target(target):
    """Parse strict host:port authority for CONNECT, allowing only port 443 hostnames."""
    if not target or any(ch in target for ch in ("/", "@", "[", "]", " ", "\t")):
        raise ProtocolError(400, "Invalid CONNECT target")
    if target.count(":") != 1:
        raise ProtocolError(400, "Invalid CONNECT authority")
    host_raw, port_raw = target.split(":", 1)
    host = host_raw.lower().rstrip(".")
    port = parse_ascii_decimal(port_raw, 5, "Invalid CONNECT port")
    if not host or port < 1 or port > 65535:
        raise ProtocolError(400, "Invalid CONNECT authority")
    return host, port


def normalize_host_header(value):
    host = value.strip()
    if not host or any(ch in host for ch in ("/", "@", " ", "\t")):
        raise ProtocolError(400, "Invalid Host header")
    if ":" in host:
        name, port = host.rsplit(":", 1)
        if port != str(UPSTREAM_PORT):
            raise ProtocolError(403, "Disallowed Host port")
        host = name
    return host.lower().rstrip(".")


def swap_auth_header(name_lower, value, session_token, upstream_key):
    """Replace ONLY the exact disposable session token inside standard auth headers.

    Returns (rewritten_value, matched).
    """
    if not value.isascii() or not session_token or name_lower not in AUTH_HEADERS:
        return value, False
    if hmac.compare_digest(value, session_token):
        return upstream_key, True
    if name_lower == "authorization" and len(value) > 7:
        prefix, rest = value[:7], value[7:]
        if prefix.lower() == "bearer " and hmac.compare_digest(rest, session_token):
            return prefix + upstream_key, True
    return value, False


def connect_upstream(host):
    """Open a verified TLS 1.2+ HTTP/1.1 connection to an allowlisted upstream host."""
    raw = socket.create_connection((host, UPSTREAM_PORT), timeout=UPSTREAM_CONNECT_TIMEOUT)
    try:
        ctx = ssl.create_default_context()
        ctx.minimum_version = ssl.TLSVersion.TLSv1_2
        ctx.set_alpn_protocols(["http/1.1"])
        tls = ctx.wrap_socket(raw, server_hostname=host)
        tls.settimeout(IO_TIMEOUT)
        return tls
    except BaseException:
        raw.close()
        raise


def send_error(sock, status, reason):
    body = f"{reason}\n".encode("ascii", errors="replace")
    response = (
        f"HTTP/1.1 {status} {reason}\r\n"
        f"Content-Type: text/plain\r\n"
        f"Content-Length: {len(body)}\r\n"
        f"Connection: close\r\n\r\n"
    ).encode("ascii") + body
    try:
        sock.sendall(response)
    except OSError:
        pass


def parse_framing(headers, is_request):
    """Return ('chunked', None), ('length', n), or ('none'/'eof', None); reject smuggling."""
    err_status = 400 if is_request else 502
    te_values = [v.lower() for k, v in headers if k.lower() == "transfer-encoding"]
    cl_values = [v for k, v in headers if k.lower() == "content-length"]
    if te_values and cl_values:
        raise ProtocolError(err_status, "Conflicting Content-Length and Transfer-Encoding")
    if len(cl_values) > 1:
        raise ProtocolError(err_status, "Duplicate Content-Length")
    if te_values:
        if len(te_values) != 1 or te_values[0] != "chunked":
            raise ProtocolError(err_status, "Unsupported Transfer-Encoding")
        return "chunked", None
    if cl_values:
        try:
            length = parse_ascii_decimal(cl_values[0], 18, "Invalid Content-Length")
        except ProtocolError as err:
            raise ProtocolError(err_status, str(err)) from None
        if is_request and length > MAX_BODY_BYTES:
            raise ProtocolError(413, "Request body too large")
        return "length", length
    return ("none" if is_request else "eof"), None


def _send_checked(writer, data, check_early):
    if check_early is not None:
        early = check_early()
        if early is not None:
            return early
    try:
        writer.sendall(data)
    except OSError:
        if check_early is not None:
            early = check_early()
            if early is not None:
                return early
        raise
    return None


def relay_length(reader, writer, length, redactor=None, check_early=None):
    remaining = length
    while remaining > 0:
        if check_early is not None:
            early = check_early()
            if early is not None:
                return early
        chunk = reader.read_some(min(CHUNK_SLICE_BYTES, remaining))
        if not chunk:
            raise ProtocolError(502, "Premature EOF in body")
        remaining -= len(chunk)
        out = redactor.feed(chunk) if redactor else chunk
        if out:
            early = _send_checked(writer, out, check_early)
            if early is not None:
                return early
    if redactor:
        tail = redactor.flush()
        if tail:
            writer.sendall(tail)
    return None


def relay_chunked(reader, writer, redactor=None, max_bytes=None, check_early=None):
    """Stream chunked bodies in bounded slices while enforcing aggregate max_bytes when set."""
    total = 0
    while True:
        if check_early is not None:
            early = check_early()
            if early is not None:
                return early
        size_line = reader.read_line()
        if size_line is None:
            raise ProtocolError(502, "Premature EOF in chunked stream")
        size_part = size_line.split(b";", 1)[0].strip()
        try:
            size = int(size_part, 16)
        except ValueError:
            raise ProtocolError(400, "Invalid chunk size") from None
        if size < 0:
            raise ProtocolError(400, "Invalid chunk size")
        if max_bytes is not None and (size > max_bytes or total + size > max_bytes):
            raise ProtocolError(413, "Request body too large")
        if size == 0:
            if redactor:
                tail = redactor.flush()
                if tail:
                    writer.sendall(f"{len(tail):x}\r\n".encode("ascii") + tail + b"\r\n")
            early = _send_checked(writer, b"0\r\n", check_early)
            if early is not None:
                return early
            # Forward optional trailers until terminating blank line, redacting reflected keys.
            while True:
                trailer = reader.read_line()
                if trailer is None:
                    raise ProtocolError(502, "Premature EOF in chunked trailers")
                if not trailer:
                    return _send_checked(writer, b"\r\n", check_early)
                if redactor and redactor.secret and redactor.secret in trailer:
                    name, sep, val = trailer.partition(b":")
                    if sep:
                        trailer = (
                            name.replace(redactor.secret, redactor.mask)
                            + sep
                            + val.replace(redactor.secret, redactor.mask)
                        )
                    else:
                        trailer = trailer.replace(redactor.secret, redactor.mask)
                early = _send_checked(writer, trailer + b"\r\n", check_early)
                if early is not None:
                    return early
        total += size
        remaining = size
        while remaining > 0:
            if check_early is not None:
                early = check_early()
                if early is not None:
                    return early
            part = reader.read_some(min(CHUNK_SLICE_BYTES, remaining))
            if not part:
                raise ProtocolError(502, "Premature EOF in chunked stream")
            remaining -= len(part)
            out = redactor.feed(part) if redactor else part
            if out:
                early = _send_checked(
                    writer, f"{len(out):x}\r\n".encode("ascii") + out + b"\r\n", check_early
                )
                if early is not None:
                    return early
        reader.read_crlf()


def relay_eof(reader, writer, redactor):
    while True:
        chunk = reader.read_some(CHUNK_SLICE_BYTES)
        if not chunk:
            break
        out = redactor.feed(chunk)
        if out:
            writer.sendall(out)
    tail = redactor.flush()
    if tail:
        writer.sendall(tail)


def connection_closes(version, headers):
    tokens = {
        tok.strip().lower()
        for k, v in headers if k.lower() == "connection"
        for tok in v.split(",")
    }
    if "close" in tokens:
        return True
    if version == "HTTP/1.0" and "keep-alive" not in tokens:
        return True
    return False


def expects_continue(headers):
    return any(
        k.lower() == "expect" and "100-continue" in v.lower()
        for k, v in headers
    )


def validate_response_encoding(headers):
    """Reject any non-identity Content-Encoding so compressed bodies cannot bypass redaction."""
    for k, v in headers:
        if k.lower() != "content-encoding":
            continue
        tokens = [tok.strip().lower() for tok in v.split(",")]
        if not any(tokens) or any(tok not in ("", "identity") for tok in tokens):
            raise ProtocolError(502, "Unsupported upstream Content-Encoding")


def format_response_head(resp_start, resp_headers, secret):
    mask = "*" * len(secret) if secret else ""
    parts = resp_start.split(" ", 2)
    if len(parts) == 3 and secret and secret in parts[2]:
        parts[2] = parts[2].replace(secret, mask)
        safe_start = " ".join(parts)
    else:
        safe_start = resp_start
    safe_headers = [
        (
            k.replace(secret, mask) if secret and secret in k else k,
            v.replace(secret, mask) if secret and secret in v else v,
        )
        for k, v in resp_headers
    ]
    return (
        safe_start + "\r\n"
        + "".join(f"{k}: {v}\r\n" for k, v in safe_headers)
        + "\r\n"
    ).encode("latin-1")


class BrokerHandler(socketserver.BaseRequestHandler):
    def handle(self):
        self.request.settimeout(PRE_AUTH_TIMEOUT)
        reader = BufferedReader(self.request)
        try:
            head = read_http_head(reader)
        except (ProtocolError, OSError):
            send_error(self.request, 400, "Bad Request")
            return
        if head is None:
            return
        start_line, _ = head
        parts = start_line.split(" ")
        if len(parts) != 3 or not parts[2].startswith("HTTP/1."):
            send_error(self.request, 400, "Bad Request")
            return
        method, target, _ = parts
        if method != "CONNECT":
            send_error(self.request, 405, "Method Not Allowed")
            return
        try:
            host, port = parse_connect_target(target)
        except ProtocolError as err:
            send_error(self.request, err.status, str(err))
            return
        if port != UPSTREAM_PORT or host not in self.server.allowlist:
            send_error(self.request, 403, "Forbidden")
            return
        try:
            self.request.sendall(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            tls_client = self.server.server_ssl.wrap_socket(self.request, server_side=True)
            tls_client.settimeout(PRE_AUTH_TIMEOUT)
        except OSError:
            return
        try:
            self._serve_tunnel(tls_client, host)
        finally:
            self._close_quietly(tls_client)

    def _read_upstream_head(self, upstream_reader):
        try:
            resp_head = read_http_head(upstream_reader)
        except ProtocolError as err:
            raise ProtocolError(502, str(err)) from None
        if resp_head is None:
            raise ProtocolError(502, "Empty upstream response")
        resp_start, resp_headers = resp_head
        resp_parts = resp_start.split(" ", 2)
        if (len(resp_parts) < 2 or len(resp_parts[1]) != 3
                or not resp_parts[1].isascii() or not resp_parts[1].isdigit()):
            raise ProtocolError(502, "Malformed upstream status")
        return resp_start, resp_headers, resp_parts[0], int(resp_parts[1])

    def _forward_upstream_head(self, upstream_reader, tls_client, method):
        resp_start, resp_headers, resp_version, status = self._read_upstream_head(upstream_reader)
        if status == 101:
            raise ProtocolError(502, "Unexpected upstream upgrade")
        no_body = method == "HEAD" or (100 <= status < 200) or status in (204, 304)
        if no_body:
            resp_mode, resp_length = "none", None
        else:
            validate_response_encoding(resp_headers)
            resp_mode, resp_length = parse_framing(resp_headers, is_request=False)
        tls_client.sendall(
            format_response_head(resp_start, resp_headers, self.server.upstream_key)
        )
        return resp_headers, resp_version, status, resp_mode, resp_length

    def _poll_early_upstream_response(self, upstream_reader, tls_client, method):
        """Forward any ready upstream interim responses; return early final tuple if status >= 200."""
        while upstream_reader.try_fill_nonblocking() == "data":
            resp_headers, resp_version, status, resp_mode, resp_length = self._forward_upstream_head(
                upstream_reader, tls_client, method
            )
            if 100 <= status < 200:
                continue
            return resp_headers, resp_version, status, resp_mode, resp_length
        return None

    def _await_continue_or_body(self, client_reader, upstream_reader, method):
        """Wait for 100 Continue / early final from upstream or eager body upload from client."""
        tls_client = client_reader.sock
        upstream = upstream_reader.sock
        deadline = time.monotonic() + IO_TIMEOUT
        while True:
            up_state = upstream_reader.try_fill_nonblocking()
            if up_state == "empty":
                if client_reader.try_fill_nonblocking() != "empty":
                    return True, None
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise socket.timeout("expect 100-continue wait timed out")
                readable, _, _ = select.select([upstream, tls_client], [], [], remaining)
                if not readable:
                    raise socket.timeout("expect 100-continue wait timed out")
                continue
            resp_headers, resp_version, status, resp_mode, resp_length = self._forward_upstream_head(
                upstream_reader, tls_client, method
            )
            if status == 100:
                return True, None
            if 100 < status < 200:
                continue
            return False, (resp_headers, resp_version, status, resp_mode, resp_length)

    @staticmethod
    def _close_quietly(sock):
        try:
            sock.close()
        except OSError:
            pass

    @staticmethod
    def _upstream_idle_readable(upstream_reader):
        """True when an idle upstream socket has unread data, close_notify, or EOF."""
        upstream = upstream_reader.sock
        if upstream_reader.buf or upstream.pending() > 0:
            return True
        try:
            ready, _, _ = select.select([upstream], [], [], 0)
            return bool(ready)
        except OSError:
            return True

    @staticmethod
    def _relay_request_body(client_reader, upstream, req_mode, req_length, check_early):
        if req_mode == "length":
            return relay_length(client_reader, upstream, req_length, check_early=check_early)
        if req_mode == "chunked":
            return relay_chunked(
                client_reader, upstream, max_bytes=MAX_BODY_BYTES, check_early=check_early
            )
        return None

    def _wait_for_next_request(self, client_reader, upstream_reader):
        """Observe idle upstream closure before accepting the next keep-alive request."""
        tls_client = client_reader.sock
        if upstream_reader is None or client_reader.buf or tls_client.pending() > 0:
            return upstream_reader
        upstream = upstream_reader.sock
        if self._upstream_idle_readable(upstream_reader):
            self._close_quietly(upstream)
            return None
        timeout = tls_client.gettimeout()
        try:
            readable, _, _ = select.select([tls_client, upstream], [], [], timeout)
        except OSError:
            self._close_quietly(upstream)
            return None
        if not readable:
            raise socket.timeout("idle tunnel timeout")
        if upstream in readable:
            self._close_quietly(upstream)
            return None
        return upstream_reader

    def _serve_tunnel(self, tls_client, target_host):
        client_reader = BufferedReader(tls_client)
        upstream_reader = None
        try:
            while True:
                try:
                    upstream_reader = self._wait_for_next_request(client_reader, upstream_reader)
                    head = read_http_head(client_reader)
                except ProtocolError as err:
                    send_error(tls_client, err.status, str(err))
                    return
                except OSError:
                    return
                if head is None:
                    return
                start_line, headers = head
                parts = start_line.split(" ")
                if len(parts) != 3 or not parts[2].startswith("HTTP/1."):
                    send_error(tls_client, 400, "Bad Request")
                    return
                method, _path, req_version = parts
                try:
                    host_headers = [v for k, v in headers if k.lower() == "host"]
                    if len(host_headers) > 1:
                        raise ProtocolError(400, "Duplicate Host header")
                    if host_headers and normalize_host_header(host_headers[0]) != target_host:
                        raise ProtocolError(403, "Host mismatch")
                    if any(k.lower() == "upgrade" for k, _ in headers):
                        raise ProtocolError(501, "Upgrade Not Supported")
                    req_mode, req_length = parse_framing(headers, is_request=True)
                except ProtocolError as err:
                    send_error(tls_client, err.status, str(err))
                    return

                out_headers = []
                authenticated = False
                for name, value in headers:
                    lower = name.lower()
                    if lower in HOP_BY_HOP or lower == "accept-encoding":
                        continue
                    rewritten, matched = swap_auth_header(
                        lower, value, self.server.session_token, self.server.upstream_key
                    )
                    if matched:
                        authenticated = True
                    out_headers.append((name, rewritten))
                if not authenticated:
                    send_error(tls_client, 403, "Missing or invalid session token")
                    return
                tls_client.settimeout(IO_TIMEOUT)
                if not host_headers:
                    out_headers.insert(0, ("Host", target_host))
                out_headers.append(("Accept-Encoding", "identity"))

                req_wire = (
                    start_line + "\r\n"
                    + "".join(f"{k}: {v}\r\n" for k, v in out_headers)
                    + "\r\n"
                ).encode("latin-1")

                # Reconnect before writing if an idle upstream closed (never replay after writing).
                if upstream_reader is not None and self._upstream_idle_readable(upstream_reader):
                    self._close_quietly(upstream_reader.sock)
                    upstream_reader = None
                # Lazily connect upstream on first authenticated request (never on CONNECT alone).
                if upstream_reader is None:
                    try:
                        upstream_reader = BufferedReader(connect_upstream(target_host))
                    except OSError:
                        send_error(tls_client, 502, "Bad Gateway")
                        return

                early_final = None
                try:
                    upstream_reader.sock.sendall(req_wire)
                    has_body = (req_mode == "length" and req_length > 0) or req_mode == "chunked"
                    send_body = True
                    expect_cont = has_body and expects_continue(headers)
                    if expect_cont:
                        send_body, early_final = self._await_continue_or_body(
                            client_reader, upstream_reader, method
                        )
                    if send_body:
                        check_early = (
                            (lambda: self._poll_early_upstream_response(
                                upstream_reader, tls_client, method
                            ))
                            if expect_cont else None
                        )
                        early_final = self._relay_request_body(
                            client_reader, upstream_reader.sock, req_mode, req_length,
                            check_early=check_early,
                        )
                except ProtocolError as err:
                    send_error(tls_client, err.status, str(err))
                    return
                except OSError:
                    send_error(tls_client, 502, "Bad Gateway")
                    return

                # Read upstream response head (forwarding any 1xx interim responses).
                try:
                    if early_final is not None:
                        resp_headers, resp_version, status, resp_mode, resp_length = early_final
                    else:
                        while True:
                            resp_headers, resp_version, status, resp_mode, resp_length = (
                                self._forward_upstream_head(upstream_reader, tls_client, method)
                            )
                            if 100 <= status < 200:
                                continue
                            break
                except ProtocolError as err:
                    send_error(tls_client, err.status, str(err))
                    return
                except OSError:
                    send_error(tls_client, 502, "Bad Gateway")
                    return

                # Stream response body after the validated final head has been sent.
                try:
                    if resp_mode != "none":
                        redactor = StreamRedactor(self.server.upstream_key)
                        if resp_mode == "length":
                            relay_length(upstream_reader, tls_client, resp_length, redactor=redactor)
                        elif resp_mode == "chunked":
                            relay_chunked(upstream_reader, tls_client, redactor=redactor)
                        else:
                            relay_eof(upstream_reader, tls_client, redactor=redactor)
                            return
                except (ProtocolError, OSError):
                    return

                if (early_final is not None
                        or connection_closes(req_version, headers)
                        or connection_closes(resp_version, resp_headers)):
                    return
        finally:
            if upstream_reader is not None:
                self._close_quietly(upstream_reader.sock)


class BrokerServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, server_address, cert_file, key_file, allowlist, session_token, upstream_key):
        self.allowlist = frozenset(h.strip().lower().rstrip(".") for h in allowlist if h.strip())
        self.session_token = session_token
        self.upstream_key = upstream_key
        self.conn_slots = threading.BoundedSemaphore(MAX_CONCURRENT_CONNS)
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.minimum_version = ssl.TLSVersion.TLSv1_2
        ctx.load_cert_chain(certfile=str(cert_file), keyfile=str(key_file))
        ctx.set_alpn_protocols(["http/1.1"])
        self.server_ssl = ctx
        super().__init__(server_address, BrokerHandler)

    def process_request(self, request, client_address):
        if not self.conn_slots.acquire(blocking=False):
            try:
                send_error(request, 503, "Service Unavailable")
            finally:
                self.shutdown_request(request)
            return
        try:
            super().process_request(request, client_address)
        except BaseException:
            self.conn_slots.release()
            raise

    def process_request_thread(self, request, client_address):
        try:
            super().process_request_thread(request, client_address)
        finally:
            self.conn_slots.release()


def resolve_bind_address(bind_host):
    """Resolve worker-facing alias (retrying briefly while container DNS settles)."""
    if bind_host in ("127.0.0.1", "localhost", "::1"):
        return bind_host
    deadline = time.monotonic() + 3.0
    while True:
        try:
            return socket.gethostbyname(bind_host)
        except OSError:
            if time.monotonic() >= deadline:
                raise
            time.sleep(0.05)


def write_ready_marker(path):
    target = Path(path)
    tmp = target.parent / f".{target.name}.{os.getpid()}.tmp"
    tmp.write_text("ready\n")
    os.replace(tmp, target)


def main():
    bind_host = os.environ["BROKER_BIND_HOST"]
    port = int(os.environ["BROKER_PORT"])
    cert_file = os.environ["BROKER_CERT"]
    key_file = os.environ["BROKER_KEY"]
    allowlist = os.environ["BROKER_ALLOWLIST"].split(",")
    session_token = os.environ["BROKER_SESSION_TOKEN"]
    upstream_key = os.environ["FACTORY_API_KEY"]
    ready_file = os.environ["BROKER_READY_FILE"]
    bind_ip = resolve_bind_address(bind_host)
    server = BrokerServer(
        (bind_ip, port), cert_file, key_file, allowlist, session_token, upstream_key
    )

    def stop(_signum, _frame):
        threading.Thread(target=server.shutdown, daemon=True).start()

    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)
    write_ready_marker(ready_file)
    try:
        server.serve_forever(poll_interval=0.2)
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
