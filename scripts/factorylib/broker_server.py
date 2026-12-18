"""Standalone per-run HTTPS CONNECT credential-injecting inference broker.

Runs inside a capability-free container using only the Python standard library.
Allows only CONNECT to explicitly allowlisted Factory inference hosts on port 443,
terminates TLS with an ephemeral per-run certificate, swaps ONLY the verified
per-run session token in standard auth headers for the upstream FACTORY_API_KEY,
connects upstream with verified TLS, and redacts any reflected upstream key.
"""

import os
from pathlib import Path
import signal
import socket
import socketserver
import ssl
import sys
import threading


MAX_HEADER_BYTES = 65536
MAX_HEADERS = 128
MAX_BODY_BYTES = 64 * 1024 * 1024
IO_TIMEOUT = 120.0
UPSTREAM_CONNECT_TIMEOUT = 30.0
AUTH_HEADERS = frozenset({"authorization", "x-api-key", "x-factory-api-key"})
HOP_BY_HOP = frozenset({"proxy-connection", "proxy-authorization"})


class ProtocolError(ValueError):
    """Malformed or disallowed HTTP/1.1 framing."""

    def __init__(self, status, reason):
        super().__init__(reason)
        self.status = status
        self.reason = reason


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

    def _fill(self, limit=65536):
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

    def read_exact(self, count):
        while len(self.buf) < count:
            if not self._fill(min(65536, max(4096, count - len(self.buf)))):
                raise ProtocolError(400, "Unexpected EOF in body")
        out = bytes(self.buf[:count])
        del self.buf[:count]
        return out

    def read_some(self, limit=65536):
        if self.buf:
            out = bytes(self.buf[:limit])
            del self.buf[:limit]
            return out
        return self.sock.recv(limit)


def read_http_head(reader):
    """Read start-line and headers; return None on clean EOF before start-line."""
    start = reader.read_line()
    if start is None:
        return None
    if b"\x00" in start:
        raise ProtocolError(400, "Invalid start line")
    total = len(start) + 2
    headers = []
    while True:
        line = reader.read_line(MAX_HEADER_BYTES - total)
        if line is None:
            raise ProtocolError(400, "Unexpected EOF in headers")
        total += len(line) + 2
        if total > MAX_HEADER_BYTES:
            raise ProtocolError(431, "Header fields too large")
        if not line:
            break
        if len(headers) >= MAX_HEADERS or b":" not in line or b"\x00" in line:
            raise ProtocolError(400, "Malformed header")
        name_raw, value_raw = line.split(b":", 1)
        name = name_raw.decode("latin-1")
        if not name or any(ch.isspace() for ch in name):
            raise ProtocolError(400, "Malformed header name")
        headers.append((name, value_raw.decode("latin-1").strip()))
    return start.decode("latin-1"), headers


def parse_connect_target(target):
    """Parse strict host:port authority for CONNECT, allowing only port 443 hostnames."""
    if not target or any(ch in target for ch in ("/", "@", "[", "]", " ", "\t")):
        raise ProtocolError(400, "Invalid CONNECT target")
    if target.count(":") != 1:
        raise ProtocolError(400, "Invalid CONNECT authority")
    host_raw, port_raw = target.split(":", 1)
    if not port_raw.isdigit():
        raise ProtocolError(400, "Invalid CONNECT port")
    host = host_raw.lower().rstrip(".")
    port = int(port_raw)
    if not host or port < 1 or port > 65535:
        raise ProtocolError(400, "Invalid CONNECT authority")
    return host, port


def normalize_host_header(value):
    host = value.strip()
    if not host or any(ch in host for ch in ("/", "@", " ", "\t")):
        raise ProtocolError(400, "Invalid Host header")
    if ":" in host:
        name, port = host.rsplit(":", 1)
        if port != "443":
            raise ProtocolError(403, "Disallowed Host port")
        host = name
    return host.lower().rstrip(".")


def swap_auth_header(name_lower, value, session_token, upstream_key):
    """Replace ONLY the exact disposable session token inside standard auth headers."""
    if not session_token or name_lower not in AUTH_HEADERS:
        return value
    if value == session_token:
        return upstream_key
    if name_lower == "authorization" and len(value) > 7:
        prefix, rest = value[:7], value[7:]
        if prefix.lower() == "bearer " and rest == session_token:
            return prefix + upstream_key
    return value


def connect_upstream(host, port, timeout=UPSTREAM_CONNECT_TIMEOUT):
    """Open a verified TLS 1.2+ HTTP/1.1 connection to an allowlisted upstream host."""
    raw = socket.create_connection((host, port), timeout=timeout)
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
    te_values = [v.lower() for k, v in headers if k.lower() == "transfer-encoding"]
    cl_values = [v for k, v in headers if k.lower() == "content-length"]
    if te_values and cl_values:
        raise ProtocolError(400, "Conflicting Content-Length and Transfer-Encoding")
    if len(cl_values) > 1:
        raise ProtocolError(400, "Duplicate Content-Length")
    if te_values:
        if len(te_values) != 1 or te_values[0] != "chunked":
            raise ProtocolError(400, "Unsupported Transfer-Encoding")
        return "chunked", None
    if cl_values:
        raw = cl_values[0]
        if not raw.isdigit():
            raise ProtocolError(400, "Invalid Content-Length")
        length = int(raw)
        if is_request and length > MAX_BODY_BYTES:
            raise ProtocolError(413, "Request body too large")
        return "length", length
    return ("none" if is_request else "eof"), None


def relay_length(reader, writer, length, redactor=None):
    remaining = length
    while remaining > 0:
        chunk = reader.read_some(min(65536, remaining))
        if not chunk:
            raise ProtocolError(502, "Premature EOF in body")
        remaining -= len(chunk)
        out = redactor.feed(chunk) if redactor else chunk
        if out:
            writer.sendall(out)
    if redactor:
        tail = redactor.flush()
        if tail:
            writer.sendall(tail)


def relay_chunked(reader, writer, redactor=None):
    while True:
        size_line = reader.read_line()
        if size_line is None:
            raise ProtocolError(502, "Premature EOF in chunked stream")
        size_part = size_line.split(b";", 1)[0].strip()
        try:
            size = int(size_part, 16)
        except ValueError:
            raise ProtocolError(400, "Invalid chunk size") from None
        if size < 0 or size > MAX_BODY_BYTES:
            raise ProtocolError(400, "Invalid chunk size")
        if size == 0:
            if redactor:
                tail = redactor.flush()
                if tail:
                    writer.sendall(f"{len(tail):x}\r\n".encode("ascii") + tail + b"\r\n")
            writer.sendall(b"0\r\n")
            # Forward optional trailers until terminating blank line.
            while True:
                trailer = reader.read_line()
                if trailer is None:
                    raise ProtocolError(502, "Premature EOF in chunked trailers")
                if not trailer:
                    writer.sendall(b"\r\n")
                    return
                writer.sendall(trailer + b"\r\n")
        payload = reader.read_exact(size)
        crlf = reader.read_exact(2)
        if crlf != b"\r\n":
            raise ProtocolError(400, "Malformed chunk terminator")
        out = redactor.feed(payload) if redactor else payload
        if out:
            writer.sendall(f"{len(out):x}\r\n".encode("ascii") + out + b"\r\n")


def relay_eof(reader, writer, redactor=None):
    while True:
        chunk = reader.read_some(65536)
        if not chunk:
            break
        out = redactor.feed(chunk) if redactor else chunk
        if out:
            writer.sendall(out)
    if redactor:
        tail = redactor.flush()
        if tail:
            writer.sendall(tail)


def relay_bidirectional(client_reader, client_sock, upstream_reader, upstream_sock, upstream_key):
    """Relay upgraded streams (e.g., WebSocket 101) while redacting upstream_key."""
    def pump(src_reader, dst_sock, secret):
        redactor = StreamRedactor(secret) if secret else None
        try:
            relay_eof(src_reader, dst_sock, redactor=redactor)
        except OSError:
            pass
        finally:
            try:
                dst_sock.shutdown(socket.SHUT_WR)
            except OSError:
                pass

    t1 = threading.Thread(target=pump, args=(client_reader, upstream_sock, None), daemon=True)
    t2 = threading.Thread(target=pump, args=(upstream_reader, client_sock, upstream_key), daemon=True)
    t1.start()
    t2.start()
    t1.join()
    t2.join()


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


class BrokerHandler(socketserver.BaseRequestHandler):
    def handle(self):
        self.request.settimeout(IO_TIMEOUT)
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
            send_error(self.request, err.status, err.reason)
            return
        if port != 443 or host not in self.server.allowlist:
            send_error(self.request, 403, "Forbidden")
            return
        try:
            self.request.sendall(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            tls_client = self.server.server_ssl.wrap_socket(self.request, server_side=True)
            tls_client.settimeout(IO_TIMEOUT)
        except OSError:
            return
        try:
            self._serve_tunnel(tls_client, host)
        finally:
            try:
                tls_client.close()
            except OSError:
                pass

    def _serve_tunnel(self, tls_client, target_host):
        client_reader = BufferedReader(tls_client)
        upstream = None
        upstream_reader = None
        try:
            while True:
                try:
                    head = read_http_head(client_reader)
                except ProtocolError as err:
                    send_error(tls_client, err.status, err.reason)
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
                    req_mode, req_length = parse_framing(headers, is_request=True)
                except ProtocolError as err:
                    send_error(tls_client, err.status, err.reason)
                    return

                out_headers = []
                upgraded = False
                for name, value in headers:
                    lower = name.lower()
                    if lower in HOP_BY_HOP:
                        continue
                    if lower == "upgrade":
                        upgraded = True
                    rewritten = swap_auth_header(
                        lower, value, self.server.session_token, self.server.upstream_key
                    )
                    out_headers.append((name, rewritten))
                if not host_headers:
                    out_headers.insert(0, ("Host", target_host))

                req_wire = (
                    start_line + "\r\n"
                    + "".join(f"{k}: {v}\r\n" for k, v in out_headers)
                    + "\r\n"
                ).encode("latin-1")

                # Lazily connect upstream on first real request (never on CONNECT alone).
                if upstream is None:
                    try:
                        upstream = connect_upstream(target_host, 443)
                        upstream_reader = BufferedReader(upstream)
                    except OSError:
                        send_error(tls_client, 502, "Bad Gateway")
                        return

                try:
                    upstream.sendall(req_wire)
                    if req_mode == "length":
                        relay_length(client_reader, upstream, req_length)
                    elif req_mode == "chunked":
                        relay_chunked(client_reader, upstream)
                except (ProtocolError, OSError):
                    send_error(tls_client, 502, "Bad Gateway")
                    return

                # Read upstream response (forwarding any 1xx interim responses other than 101).
                try:
                    while True:
                        resp_head = read_http_head(upstream_reader)
                        if resp_head is None:
                            raise ProtocolError(502, "Empty upstream response")
                        resp_start, resp_headers = resp_head
                        resp_parts = resp_start.split(" ", 2)
                        if len(resp_parts) < 2 or not resp_parts[1].isdigit():
                            raise ProtocolError(502, "Malformed upstream status")
                        resp_version = resp_parts[0]
                        status = int(resp_parts[1])
                        secret = self.server.upstream_key
                        mask = "*" * len(secret)
                        safe_headers = [
                            (k, v.replace(secret, mask) if secret and secret in v else v)
                            for k, v in resp_headers
                        ]
                        resp_wire = (
                            resp_start + "\r\n"
                            + "".join(f"{k}: {v}\r\n" for k, v in safe_headers)
                            + "\r\n"
                        ).encode("latin-1")
                        tls_client.sendall(resp_wire)
                        if 100 <= status < 200 and status != 101:
                            continue
                        break

                    if status == 101 and upgraded:
                        relay_bidirectional(
                            client_reader, tls_client, upstream_reader, upstream,
                            self.server.upstream_key,
                        )
                        return

                    no_body = method == "HEAD" or (100 <= status < 200) or status in (204, 304)
                    if not no_body:
                        resp_mode, resp_length = parse_framing(resp_headers, is_request=False)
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

                if connection_closes(req_version, headers) or connection_closes(resp_version, resp_headers):
                    return
        finally:
            if upstream is not None:
                try:
                    upstream.close()
                except OSError:
                    pass


class BrokerServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, server_address, cert_file, key_file, allowlist, session_token, upstream_key):
        self.allowlist = frozenset(h.strip().lower().rstrip(".") for h in allowlist if h.strip())
        self.session_token = session_token
        self.upstream_key = upstream_key
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.minimum_version = ssl.TLSVersion.TLSv1_2
        ctx.load_cert_chain(certfile=str(cert_file), keyfile=str(key_file))
        ctx.set_alpn_protocols(["http/1.1"])
        self.server_ssl = ctx
        super().__init__(server_address, BrokerHandler)


def write_ready_marker(path):
    target = Path(path)
    tmp = target.parent / f".{target.name}.{os.getpid()}.tmp"
    tmp.write_text("ready\n")
    os.replace(tmp, target)


def main():
    port = int(os.environ.get("BROKER_PORT", "3128"))
    cert_file = os.environ["BROKER_CERT"]
    key_file = os.environ["BROKER_KEY"]
    allowlist = os.environ["BROKER_ALLOWLIST"].split(",")
    session_token = os.environ["BROKER_SESSION_TOKEN"]
    upstream_key = os.environ["FACTORY_API_KEY"]
    ready_file = os.environ.get("BROKER_READY_FILE", "")
    server = BrokerServer(
        ("0.0.0.0", port), cert_file, key_file, allowlist, session_token, upstream_key
    )

    def stop(_signum, _frame):
        threading.Thread(target=server.shutdown, daemon=True).start()

    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)
    if ready_file:
        write_ready_marker(ready_file)
    try:
        server.serve_forever(poll_interval=0.2)
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
