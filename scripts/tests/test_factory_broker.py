"""Offline TLS, protocol, isolation, and lifecycle tests for the inference broker."""

import gzip
import json
import os
from pathlib import Path
import socket
import time
import socketserver
import ssl
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from factorylib import broker, broker_server  # noqa: E402
from factorylib.broker import ALLOWLIST, InferenceBroker, _verify_isolated_network, mint_pki  # noqa: E402


def _read_exact(reader, count):
    """Test-only exact-count reader built on BufferedReader.read_some."""
    out = bytearray()
    while len(out) < count:
        chunk = reader.read_some(count - len(out))
        if not chunk:
            raise broker_server.ProtocolError(400, "Unexpected EOF in body")
        out.extend(chunk)
    return bytes(out)


def _write_pki_docker_fake(directory, fail_on_call=None):
    """Fake docker that validates mint_pki sandbox flags and mints pure-Python P-256 certs into /pki."""
    tests_dir = str(Path(__file__).resolve().parent)
    script = Path(directory) / "docker-pki-fake"
    script.write_text(f"""#!/usr/bin/env python3
import json, pathlib, re, sys
sys.path.insert(0, {tests_dir!r})
from fake_broker_pki import mint_test_pki
root = pathlib.Path({str(directory)!r})
args = sys.argv[1:]
with (root / 'pki-calls.jsonl').open('a') as stream:
    stream.write(json.dumps(args) + '\\n')
if args[:1] == ['ps']:
    sys.exit(0)
if args[:1] == ['rm']:
    sys.exit(0)
count_file = root / 'pki-count'
count = int(count_file.read_text()) if count_file.exists() else 0
count += 1
count_file.write_text(str(count))
if {fail_on_call!r} is not None and count == {fail_on_call!r}:
    sys.exit(1)
mounts = [args[i + 1] for i, a in enumerate(args) if a == '--mount']
pki_mount = next(m for m in mounts if 'target=/pki' in m)
pki_dir = pathlib.Path(pki_mount.split('source=', 1)[1].split(',', 1)[0])
ep_idx = args.index('--entrypoint')
assert args[ep_idx + 1] == '/bin/sh'
cmd = args[ep_idx + 4]
assert 'openssl req -x509' in cmd and '-CA /pki/ca.pem -CAkey /tmp/ca.key' in cmd
san_match = re.search(r'subjectAltName=([^"\\s]+)', cmd)
assert san_match, 'mint command missing subjectAltName'
dns_names = [entry[4:] for entry in san_match.group(1).split(',') if entry.startswith('DNS:')]
assert dns_names, 'mint command missing DNS SAN entries'
ca_pem, srv_pem, srv_key = mint_test_pki(dns_names)
(pki_dir / 'ca.pem').write_text(ca_pem)
(pki_dir / 'server.pem').write_text(srv_pem)
(pki_dir / 'server.key').write_text(srv_key)
sys.exit(0)
""")
    script.chmod(0o755)
    return script


class _UpstreamHandler(socketserver.BaseRequestHandler):
    """Minimal TLS HTTP/1.1 upstream fixture supporting SSE, 100-continue, and early rejection."""

    def handle(self):
        self.request.settimeout(5.0)
        tls = self.server.ssl_ctx.wrap_socket(self.request, server_side=True)
        tls.settimeout(5.0)
        reader = broker_server.BufferedReader(tls)
        try:
            while True:
                head = broker_server.read_http_head(reader)
                if head is None:
                    return
                start, headers = head
                parts = start.split(" ")
                path = parts[1]
                hdr_map = {k.lower(): v for k, v in headers}
                if path == "/expect-reject":
                    self.server.received.append({
                        "start": start,
                        "headers": hdr_map,
                        "body": "",
                    })
                    body_out = b"early-rejection"
                    tls.sendall(
                        f"HTTP/1.1 413 Payload Too Large\r\n"
                        f"Content-Length: {len(body_out)}\r\n"
                        f"Connection: close\r\n\r\n".encode("ascii") + body_out
                    )
                    return
                if path == "/expect-reject-after-slice":
                    first_slice = _read_exact(reader, 256)
                    self.server.received.append({
                        "start": start,
                        "headers": hdr_map,
                        "body": first_slice.decode("utf-8", errors="replace"),
                    })
                    body_out = b"early-after-slice"
                    tls.sendall(
                        f"HTTP/1.1 413 Payload Too Large\r\n"
                        f"Content-Length: {len(body_out)}\r\n"
                        f"Connection: close\r\n\r\n".encode("ascii") + body_out
                    )
                    return
                if path == "/expect-continue" and "100-continue" in hdr_map.get("expect", "").lower():
                    tls.sendall(b"HTTP/1.1 100 Continue\r\n\r\n")
                mode, length = broker_server.parse_framing(headers, is_request=True)
                body = b""
                if mode == "length" and length:
                    body = _read_exact(reader, length)
                elif mode == "chunked":
                    chunks = []
                    while True:
                        size = int(reader.read_line().split(b";", 1)[0].strip(), 16)
                        if size == 0:
                            while reader.read_line():
                                pass
                            break
                        chunks.append(_read_exact(reader, size))
                        reader.read_crlf()
                    body = b"".join(chunks)
                self.server.received.append({
                    "start": start,
                    "headers": hdr_map,
                    "body": body.decode("utf-8", errors="replace"),
                })
                if path == "/sse-reflect":
                    secret = self.server.secret_to_reflect
                    half = len(secret) // 2
                    c1 = f"data: prefix-{secret[:half]}".encode("utf-8")
                    c2 = f"{secret[half:]}-suffix\n\n".encode("utf-8")
                    tls.sendall(
                        f"HTTP/1.1 200 OK\r\n"
                        f"Content-Type: text/event-stream\r\n"
                        f"Transfer-Encoding: chunked\r\n"
                        f"X-Reflected: {secret}\r\n"
                        f"\r\n"
                        f"{len(c1):x}\r\n".encode("ascii") + c1 + b"\r\n"
                        + f"{len(c2):x}\r\n".encode("ascii") + c2 + b"\r\n"
                        + b"0\r\n\r\n"
                    )
                elif path == "/reflect-metadata":
                    secret = self.server.secret_to_reflect
                    tls.sendall(
                        f"HTTP/1.1 200 OK {secret}\r\n"
                        f"Transfer-Encoding: chunked\r\n"
                        f"X-Name-{secret}: val-{secret}\r\n"
                        f"\r\n"
                        f"4\r\nbody\r\n"
                        f"0\r\n"
                        f"X-Trailer: leak-{secret}\r\n"
                        f"\r\n".encode("ascii")
                    )
                elif path == "/gzip-reflect":
                    secret = self.server.secret_to_reflect
                    gz = gzip.compress(f"compressed-{secret}".encode("utf-8"))
                    tls.sendall(
                        f"HTTP/1.1 200 OK\r\n"
                        f"Content-Encoding: gzip\r\n"
                        f"Content-Length: {len(gz)}\r\n"
                        f"\r\n".encode("ascii") + gz
                    )
                elif path == "/identity-reflect":
                    secret = self.server.secret_to_reflect
                    payload = f"plain-{secret}".encode("utf-8")
                    tls.sendall(
                        f"HTTP/1.1 200 OK\r\n"
                        f"Content-Encoding: identity\r\n"
                        f"Content-Length: {len(payload)}\r\n"
                        f"\r\n".encode("ascii") + payload
                    )
                elif path == "/bad-status-superscript":
                    tls.sendall(b"HTTP/1.1 \xb200 OK\r\nContent-Length: 0\r\n\r\n")
                    return
                elif path == "/bad-status-huge":
                    tls.sendall(b"HTTP/1.1 " + b"2" * 5000 + b" OK\r\nContent-Length: 0\r\n\r\n")
                    return
                elif path == "/bad-upstream-header":
                    tls.sendall(b"HTTP/1.1 200 OK\r\nBad Header: value\r\n\r\n")
                    return
                elif path == "/bad-upstream-truncated":
                    tls.sendall(b"HTTP/1.1 200 OK\r\nX-Partial: value")
                    tls.close()
                    return
                elif path == "/large-chunked-resp":
                    chunk = b"R" * 2048
                    tls.sendall(
                        b"HTTP/1.1 200 OK\r\n"
                        b"Transfer-Encoding: chunked\r\n\r\n"
                        + f"{len(chunk):x}\r\n".encode("ascii") + chunk + b"\r\n0\r\n\r\n"
                    )
                elif path == "/close-after-response":
                    payload = json.dumps({"ok": True, "path": path, "len": len(body)}).encode("utf-8")
                    tls.sendall(
                        f"HTTP/1.1 200 OK\r\n"
                        f"Content-Length: {len(payload)}\r\n"
                        f"\r\n".encode("ascii") + payload
                    )
                    tls.close()
                    return
                else:
                    payload = json.dumps({"ok": True, "path": path, "len": len(body)}).encode("utf-8")
                    tls.sendall(
                        f"HTTP/1.1 200 OK\r\n"
                        f"Content-Type: application/json\r\n"
                        f"Content-Length: {len(payload)}\r\n"
                        f"\r\n".encode("ascii") + payload
                    )
        except OSError:
            pass
        finally:
            try:
                tls.close()
            except OSError:
                pass


class _UpstreamServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, cert_file, key_file, secret_to_reflect):
        self.received = []
        self.secret_to_reflect = secret_to_reflect
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.minimum_version = ssl.TLSVersion.TLSv1_2
        ctx.load_cert_chain(certfile=str(cert_file), keyfile=str(key_file))
        ctx.set_alpn_protocols(["http/1.1"])
        self.ssl_ctx = ctx
        super().__init__(("127.0.0.1", 0), _UpstreamHandler)


class FactoryBrokerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.fake_docker = _write_pki_docker_fake(self.root)
        self.session_token = "fk-session-" + "1" * 24
        self.upstream_key = "fk-upstream-" + "9" * 24
        self.broker_ca, self.broker_cert, self.broker_key = mint_pki(
            self.root / "broker-pki", "pinned-image@sha256:fixture",
            docker=str(self.fake_docker), owner="b" * 32,
        )
        self.up_ca, self.up_cert, self.up_key = mint_pki(
            self.root / "upstream-pki", "pinned-image@sha256:fixture",
            docker=str(self.fake_docker), owner="e" * 32,
        )
        self.upstream = _UpstreamServer(self.up_cert, self.up_key, self.upstream_key)
        self.up_thread = threading.Thread(target=self.upstream.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True)
        self.up_thread.start()
        self.addCleanup(self._stop_upstream)
        self.broker = broker_server.BrokerServer(
            ("127.0.0.1", 0),
            self.broker_cert,
            self.broker_key,
            ALLOWLIST,
            self.session_token,
            self.upstream_key,
        )
        self.broker_thread = threading.Thread(target=self.broker.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True)
        self.broker_thread.start()
        self.addCleanup(self._stop_broker)
        self.broker_port = self.broker.server_address[1]
        self.upstream_port = self.upstream.server_address[1]

    def _stop_server(self, server, thread, label, timeout=5.0):
        deadline = time.monotonic() + timeout
        stopper = threading.Thread(target=server.shutdown, daemon=True)
        stopper.start()
        stopper.join(max(0.0, deadline - time.monotonic()))
        thread.join(max(0.0, deadline - time.monotonic()))
        try:
            server.server_close()
        except OSError:
            pass
        if stopper.is_alive() or thread.is_alive():
            self.fail(f"{label} server did not shut down within {timeout}s")

    def _stop_upstream(self):
        self._stop_server(self.upstream, self.up_thread, "upstream")

    def _stop_broker(self):
        self._stop_server(self.broker, self.broker_thread, "broker")

    def _patch_upstream(self):
        real_create = socket.create_connection

        def redirect(address, *args, **kwargs):
            host, port = address
            if address == ("127.0.0.1", self.broker_port):
                return real_create(address, *args, **kwargs)
            if host in ALLOWLIST and port == 443:
                return real_create(("127.0.0.1", self.upstream_port), *args, **kwargs)
            raise AssertionError(f"unexpected upstream connection to {address!r}")

        return patch.multiple(broker_server.socket, create_connection=redirect)

    def _open_tunnel(self, host="api.factory.ai"):
        sock = socket.create_connection(("127.0.0.1", self.broker_port), timeout=5.0)
        sock.settimeout(5.0)
        sock.sendall(f"CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n\r\n".encode("ascii"))
        resp = sock.recv(512)
        self.assertTrue(resp.startswith(b"HTTP/1.1 200"), resp)
        ctx = ssl.create_default_context(cafile=str(self.broker_ca))
        return ctx.wrap_socket(sock, server_hostname=host)

    def mints_ephemeral_pki_inside_pinned_image_without_leaving_ca_key(self):
        pki_dir = self.root / "check-pki"
        sub = self.root / "pki-check-bin"
        sub.mkdir()
        fake = _write_pki_docker_fake(sub)
        ca, cert, key = mint_pki(pki_dir, "pinned-image@sha256:abc", docker=str(fake), owner="f" * 32)
        self.assertTrue(ca.is_file())
        self.assertTrue(cert.is_file())
        self.assertTrue(key.is_file())
        self.assertFalse((pki_dir / "ca.key").exists())
        self.assertEqual(key.stat().st_mode & 0o777, 0o600)
        calls = [json.loads(line) for line in (sub / "pki-calls.jsonl").read_text().splitlines()]
        self.assertEqual(len(calls), 1)
        argv = calls[0]
        self.assertIn("--network", argv)
        self.assertEqual(argv[argv.index("--network") + 1], "none")
        self.assertIn("--read-only", argv)
        self.assertIn("ALL", argv)
        self.assertEqual(argv[argv.index("--entrypoint") + 1], "/bin/sh")
        self.assertIn("openssl req", argv[-1])
        self.assertIn("pinned-image@sha256:abc", argv)
        # Failure during mint leaves no ca.key on disk; InferenceBroker.close() owns container reconciliation.
        fail_dir = self.root / "pki-fail-bin"
        fail_dir.mkdir()
        failing_fake = _write_pki_docker_fake(fail_dir, fail_on_call=1)
        with self.assertRaises(ValueError):
            mint_pki(self.root / "fail-pki", "pinned-image@sha256:abc", docker=str(failing_fake), owner="d" * 32)
        self.assertFalse((self.root / "fail-pki" / "ca.key").exists())

    def rejects_non_connect_non_allowlisted_hosts_and_non_443_ports(self):
        cases = [
            (b"GET http://api.factory.ai/ HTTP/1.1\r\nHost: api.factory.ai\r\n\r\n", b"HTTP/1.1 405"),
            (b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n", b"HTTP/1.1 403"),
            (b"CONNECT api.factory.ai:80 HTTP/1.1\r\nHost: api.factory.ai:80\r\n\r\n", b"HTTP/1.1 403"),
            (b"CONNECT evil.api.factory.ai:443 HTTP/1.1\r\nHost: evil.api.factory.ai:443\r\n\r\n", b"HTTP/1.1 403"),
            (b"CONNECT 127.0.0.1:443 HTTP/1.1\r\nHost: 127.0.0.1:443\r\n\r\n", b"HTTP/1.1 403"),
        ]
        with patch.object(broker_server, "connect_upstream", side_effect=AssertionError("must not dial upstream")) as spy:
            for wire, expected in cases:
                with self.subTest(expected=expected, wire=wire[:40]):
                    with socket.create_connection(("127.0.0.1", self.broker_port), timeout=5.0) as s:
                        s.settimeout(5.0)
                        s.sendall(wire)
                        resp = s.recv(512)
                        self.assertTrue(resp.startswith(expected), resp)
            spy.assert_not_called()

    def completes_allowlisted_tls_handshake_without_touching_upstream(self):
        with patch.object(broker_server, "connect_upstream", side_effect=AssertionError("must not dial upstream")) as spy:
            with self._open_tunnel("prem.eu.factory.ai") as tls:
                self.assertEqual(tls.version()[:3], "TLS")
            spy.assert_not_called()

    def rejects_unauthenticated_requests_before_dialing_upstream(self):
        cases = [
            ("missing-auth", b"GET /v1/models HTTP/1.1\r\nHost: api.factory.ai\r\n\r\n"),
            ("wrong-bearer", b"GET /v1/models HTTP/1.1\r\nHost: api.factory.ai\r\nAuthorization: Bearer fk-wrong\r\n\r\n"),
            ("wrong-api-key", b"GET /v1/models HTTP/1.1\r\nHost: api.factory.ai\r\nX-Api-Key: fk-wrong\r\n\r\n"),
            (
                "non-auth-header-only",
                f"GET /v1/models HTTP/1.1\r\nHost: api.factory.ai\r\nX-Custom: {self.session_token}\r\n\r\n".encode("ascii"),
            ),
        ]
        with patch.object(broker_server, "connect_upstream", side_effect=AssertionError("must not dial upstream")) as spy:
            for name, wire in cases:
                with self.subTest(case=name):
                    with self._open_tunnel("api.factory.ai") as tls:
                        tls.sendall(wire)
                        resp = tls.recv(512)
                        self.assertTrue(resp.startswith(b"HTTP/1.1 403"), resp)
            spy.assert_not_called()

    def rejects_host_mismatch_request_smuggling_and_upgrade_inside_the_tunnel(self):
        with patch.object(broker_server, "connect_upstream", side_effect=AssertionError("must not dial upstream")) as spy:
            with self._open_tunnel("api.factory.ai") as tls:
                tls.sendall(
                    f"GET /v1/models HTTP/1.1\r\nHost: evil.example\r\n"
                    f"X-Api-Key: {self.session_token}\r\n\r\n".encode("ascii")
                )
                self.assertTrue(tls.recv(512).startswith(b"HTTP/1.1 403"))
            with self._open_tunnel("api.factory.ai") as tls:
                tls.sendall(
                    f"POST /v1/messages HTTP/1.1\r\nHost: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Content-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n".encode("ascii")
                )
                self.assertTrue(tls.recv(512).startswith(b"HTTP/1.1 400"))
            with self._open_tunnel("api.factory.ai") as tls:
                tls.sendall(
                    f"GET /v1/ws HTTP/1.1\r\nHost: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Connection: Upgrade\r\nUpgrade: websocket\r\n\r\n".encode("ascii")
                )
                self.assertTrue(tls.recv(512).startswith(b"HTTP/1.1 501"))
            spy.assert_not_called()

    def swaps_only_verified_session_token_in_auth_headers_and_redacts_reflections(self):
        with patch.dict(os.environ, {"SSL_CERT_FILE": str(self.up_ca)}), self._patch_upstream():
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                # 1. Valid Bearer token + session token echoed in custom header & body (must NOT swap non-auth)
                body1 = json.dumps({"echo": self.session_token}).encode("utf-8")
                tls.sendall(
                    f"POST /v1/chat?token={self.session_token} HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"Authorization: Bearer {self.session_token}\r\n"
                    f"X-Custom-Echo: {self.session_token}\r\n"
                    f"Content-Length: {len(body1)}\r\n\r\n".encode("ascii") + body1
                )
                start, headers = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 200"), start)
                cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                self.assertEqual(json.loads(_read_exact(reader, cl))["ok"], True)

                # 2. Keep-alive second request: valid X-Api-Key + chunked SSE reflecting upstream key
                tls.sendall(
                    f"POST /sse-reflect HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Transfer-Encoding: chunked\r\n\r\n"
                    f"2\r\n{{}}\r\n0\r\n\r\n".encode("ascii")
                )
                start, headers = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 200"), start)
                hdr_map = {k.lower(): v for k, v in headers}
                self.assertNotIn(self.upstream_key, hdr_map["x-reflected"])
                self.assertEqual(hdr_map["x-reflected"], "*" * len(self.upstream_key))
                sse_chunks = []
                while True:
                    size = int(reader.read_line().split(b";", 1)[0].strip(), 16)
                    if size == 0:
                        while reader.read_line():
                            pass
                        break
                    sse_chunks.append(_read_exact(reader, size))
                    reader.read_crlf()
                sse_body = b"".join(sse_chunks).decode("utf-8")
                self.assertNotIn(self.upstream_key, sse_body)
                self.assertIn("*" * len(self.upstream_key), sse_body)

                # 3. Keep-alive third request with wrong token is rejected 403 and never forwarded upstream.
                tls.sendall(
                    b"GET /v1/wrong HTTP/1.1\r\n"
                    b"Host: api.factory.ai\r\n"
                    b"X-Api-Key: fk-wrong-token\r\n\r\n"
                )
                start, _ = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 403"), start)

        self.assertEqual(len(self.upstream.received), 2)
        req1, req2 = self.upstream.received
        self.assertEqual(req1["headers"]["authorization"], f"Bearer {self.upstream_key}")
        self.assertEqual(req1["headers"]["x-custom-echo"], self.session_token)
        self.assertNotIn(self.upstream_key, req1["start"])
        self.assertNotIn(self.upstream_key, req1["body"])
        self.assertEqual(req2["headers"]["x-api-key"], self.upstream_key)
        self.assertEqual(req2["body"], "{}")

    def relays_expect_100_continue_and_early_final_rejections(self):
        with patch.dict(os.environ, {"SSL_CERT_FILE": str(self.up_ca)}), self._patch_upstream():
            # Client waits for 100 Continue before transmitting payload.
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                payload = b"hello-delayed"
                tls.sendall(
                    f"POST /expect-continue HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Expect: 100-continue\r\n"
                    f"Content-Length: {len(payload)}\r\n\r\n".encode("ascii")
                )
                interim, _ = broker_server.read_http_head(reader)
                self.assertTrue(interim.startswith("HTTP/1.1 100"), interim)
                tls.sendall(payload)
                final_start, headers = broker_server.read_http_head(reader)
                self.assertTrue(final_start.startswith("HTTP/1.1 200"), final_start)
                cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                self.assertEqual(json.loads(_read_exact(reader, cl))["len"], len(payload))

            # Early final 413 rejection arrives without waiting for client body.
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                tls.sendall(
                    f"POST /expect-reject HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Expect: 100-continue\r\n"
                    f"Content-Length: 99999\r\n\r\n".encode("ascii")
                )
                final_start, headers = broker_server.read_http_head(reader)
                self.assertTrue(final_start.startswith("HTTP/1.1 413"), final_start)
                cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                self.assertEqual(_read_exact(reader, cl), b"early-rejection")

            # Eager client sends headers+body immediately while upstream ignores Expect and waits for body.
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                eager = b"eager-upload"
                tls.sendall(
                    f"POST /expect-ignore HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Expect: 100-continue\r\n"
                    f"Content-Length: {len(eager)}\r\n\r\n".encode("ascii") + eager
                )
                final_start, headers = broker_server.read_http_head(reader)
                self.assertTrue(final_start.startswith("HTTP/1.1 200"), final_start)
                cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                self.assertEqual(json.loads(_read_exact(reader, cl))["len"], len(eager))

            # Client sends body after a brief continue wait while upstream waits for body (no deadlock/replay).
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                delayed = b"after-timer-body"
                tls.sendall(
                    f"POST /expect-ignore-delayed HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Expect: 100-continue\r\n"
                    f"Content-Length: {len(delayed)}\r\n\r\n".encode("ascii")
                )
                time.sleep(0.05)
                tls.sendall(delayed)
                final_start, headers = broker_server.read_http_head(reader)
                self.assertTrue(final_start.startswith("HTTP/1.1 200"), final_start)
                cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                self.assertEqual(json.loads(_read_exact(reader, cl))["len"], len(delayed))

            # Eager multi-slice upload where upstream sends 413 after slice 1 and closes:
            # broker forwards 413 (not 502) and never replays request bytes.
            with patch.object(broker_server, "CHUNK_SLICE_BYTES", 256):
                with self._open_tunnel("api.factory.ai") as tls:
                    reader = broker_server.BufferedReader(tls)
                    slice1 = b"A" * 256
                    rest = b"B" * 1792
                    tls.sendall(
                        f"POST /expect-reject-after-slice HTTP/1.1\r\n"
                        f"Host: api.factory.ai\r\n"
                        f"X-Api-Key: {self.session_token}\r\n"
                        f"Expect: 100-continue\r\n"
                        f"Content-Length: {len(slice1) + len(rest)}\r\n\r\n".encode("ascii")
                        + slice1
                    )
                    time.sleep(0.05)
                    try:
                        tls.sendall(rest)
                    except OSError:
                        pass
                    final_start, headers = broker_server.read_http_head(reader)
                    self.assertTrue(final_start.startswith("HTTP/1.1 413"), final_start)
                    cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                    self.assertEqual(_read_exact(reader, cl), b"early-after-slice")

        self.assertEqual(len(self.upstream.received), 5)
        self.assertEqual(self.upstream.received[0]["body"], "hello-delayed")
        self.assertEqual(self.upstream.received[1]["body"], "")
        self.assertEqual(self.upstream.received[2]["body"], "eager-upload")
        self.assertEqual(self.upstream.received[3]["body"], "after-timer-body")
        self.assertEqual(self.upstream.received[4]["body"], "A" * 256)

    def enforces_aggregate_chunked_request_cap_and_streams_large_chunks(self):
        with (
            patch.dict(os.environ, {"SSL_CERT_FILE": str(self.up_ca)}),
            patch.object(broker_server, "MAX_BODY_BYTES", 1024),
            patch.object(broker_server, "CHUNK_SLICE_BYTES", 256),
            self._patch_upstream(),
        ):
            # Multi-chunk upload under aggregate cap with chunk larger than slice size succeeds.
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                c1 = b"A" * 600
                c2 = b"B" * 300
                tls.sendall(
                    f"POST /v1/chunked-ok HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Transfer-Encoding: chunked\r\n\r\n"
                    f"{len(c1):x}\r\n".encode("ascii") + c1 + b"\r\n"
                    + f"{len(c2):x}\r\n".encode("ascii") + c2 + b"\r\n0\r\n\r\n"
                )
                start, headers = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 200"), start)
                cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                self.assertEqual(json.loads(_read_exact(reader, cl))["len"], 900)

            # Multiple chunks each under 1024 bytes but crossing aggregate cap get 413.
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                c1 = b"X" * 600
                c2 = b"Y" * 600
                tls.sendall(
                    f"POST /v1/chunked-too-big HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Transfer-Encoding: chunked\r\n\r\n"
                    f"{len(c1):x}\r\n".encode("ascii") + c1 + b"\r\n"
                    + f"{len(c2):x}\r\n".encode("ascii") + c2 + b"\r\n0\r\n\r\n"
                )
                start, _ = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 413"), start)

            # Large chunked response (> MAX_BODY_BYTES) still streams cleanly.
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                tls.sendall(
                    f"GET /large-chunked-resp HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n\r\n".encode("ascii")
                )
                start, _ = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 200"), start)
                parts = []
                while True:
                    size = int(reader.read_line().split(b";", 1)[0].strip(), 16)
                    if size == 0:
                        while reader.read_line():
                            pass
                        break
                    parts.append(_read_exact(reader, size))
                    reader.read_crlf()
                self.assertEqual(len(b"".join(parts)), 2048)

        # Controlled reader: the relay must forward each source chunk in bounded slices,
        # never requesting or buffering the whole chunk before writing any payload.
        class ControlledReader:
            def __init__(self, wire):
                self.wire = bytearray(wire)
                self.max_requested = 0

            def read_line(self, max_len=broker_server.MAX_HEADER_BYTES):
                idx = self.wire.find(b"\r\n")
                if idx == -1:
                    raise AssertionError("controlled wire missing line terminator")
                line = bytes(self.wire[:idx])
                del self.wire[: idx + 2]
                return line

            def read_some(self, limit):
                self.max_requested = max(self.max_requested, limit)
                if not self.wire:
                    return b""
                data = bytes(self.wire[:limit])
                del self.wire[:limit]
                return data

            def read_crlf(self):
                data = bytes(self.wire[:2])
                del self.wire[:2]
                if data != b"\r\n":
                    raise broker_server.ProtocolError(400, "Malformed chunk terminator")

        class RecordingWriter:
            def __init__(self):
                self.writes = []

            def sendall(self, data):
                self.writes.append(bytes(data))

        payload = b"Z" * 600
        wire = f"{len(payload):x}\r\n".encode("ascii") + payload + b"\r\n0\r\n\r\n"
        controlled = ControlledReader(wire)
        sink = RecordingWriter()
        with patch.object(broker_server, "CHUNK_SLICE_BYTES", 256):
            broker_server.relay_chunked(controlled, sink, max_bytes=1024)
        self.assertLessEqual(controlled.max_requested, 256)
        self.assertEqual(sink.writes[0], b"100\r\n" + b"Z" * 256 + b"\r\n")
        self.assertEqual(sink.writes[-2:], [b"0\r\n", b"\r\n"])

    def reconnects_after_idle_upstream_close_without_replaying_requests(self):
        with (
            patch.dict(os.environ, {"SSL_CERT_FILE": str(self.up_ca)}),
            self._patch_upstream(),
        ):
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                tls.sendall(
                    f"GET /close-after-response HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n\r\n".encode("ascii")
                )
                start, headers = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 200"), start)
                cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                self.assertEqual(json.loads(_read_exact(reader, cl))["path"], "/close-after-response")
                # The upstream closed while idle; the next request must use a fresh connection.
                tls.sendall(
                    f"POST /v1/after-idle-close HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Content-Length: 4\r\n\r\nbody".encode("ascii")
                )
                start, headers = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 200"), start)
                cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                self.assertEqual(json.loads(_read_exact(reader, cl))["len"], 4)
        # The POST was written exactly once; nothing written before the close was replayed.
        posts = [item for item in self.upstream.received
                 if item["start"].startswith("POST /v1/after-idle-close")]
        self.assertEqual(len(posts), 1)
        self.assertEqual(posts[0]["body"], "body")

    def rejects_compressed_upstream_responses_and_redacts_response_metadata(self):
        mask = "*" * len(self.upstream_key)
        with patch.dict(os.environ, {"SSL_CERT_FILE": str(self.up_ca)}), self._patch_upstream():
            # 1. Client Accept-Encoding is rewritten to identity; status reason, header, and trailer redact secrets.
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                tls.sendall(
                    f"GET /reflect-metadata HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Accept-Encoding: gzip, deflate, br\r\n\r\n".encode("ascii")
                )
                start, headers = broker_server.read_http_head(reader)
                self.assertEqual(start, f"HTTP/1.1 200 OK {mask}")
                self.assertNotIn(self.upstream_key, start)
                hdr_map = {k.lower(): v for k, v in headers}
                self.assertEqual(hdr_map[f"x-name-{mask}"], f"val-{mask}")
                chunks = []
                trailers = []
                while True:
                    size = int(reader.read_line().split(b";", 1)[0].strip(), 16)
                    if size == 0:
                        while True:
                            line = reader.read_line()
                            if not line:
                                break
                            trailers.append(line.decode("latin-1"))
                        break
                    chunks.append(_read_exact(reader, size))
                    reader.read_crlf()
                self.assertEqual(b"".join(chunks), b"body")
                self.assertEqual(trailers, [f"X-Trailer: leak-{mask}"])
                self.assertNotIn(self.upstream_key, "\n".join(trailers))

            # 2. Upstream gzip response reflecting credential is rejected 502 before forwarding headers or body.
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                tls.sendall(
                    f"GET /gzip-reflect HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n\r\n".encode("ascii")
                )
                start, headers = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 502"), start)
                hdr_map = {k.lower(): v for k, v in headers}
                self.assertNotIn("content-encoding", hdr_map)
                cl = int(hdr_map["content-length"])
                err_body = _read_exact(reader, cl)
                self.assertIn(b"Content-Encoding", err_body)
                self.assertNotIn(self.upstream_key.encode("utf-8"), err_body)

            # 3. Explicit Content-Encoding: identity is allowed and still redacted.
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                tls.sendall(
                    f"GET /identity-reflect HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n\r\n".encode("ascii")
                )
                start, headers = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 200"), start)
                cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                body = _read_exact(reader, cl).decode("utf-8")
                self.assertEqual(body, f"plain-{mask}")

            # 4. Bare LF inside header value (CWE-444 smuggling attempt) is rejected 400 before upstream.
            received_before = len(self.upstream.received)
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                tls.sendall(
                    f"POST /v1/smuggle HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"X-Sneaky: ok\nTransfer-Encoding: chunked\r\n"
                    f"Content-Length: 0\r\n\r\n".encode("ascii")
                )
                start, _ = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 400"), start)
            self.assertEqual(len(self.upstream.received), received_before)

            # 5. Oversized aggregate headers return 431 (distinct from 400 syntax errors).
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                big_val = "A" * 16384
                tls.sendall(
                    (
                        f"GET /v1/big-headers HTTP/1.1\r\n"
                        f"Host: api.factory.ai\r\n"
                        f"X-Api-Key: {self.session_token}\r\n"
                        + "".join(f"X-Pad-{i}: {big_val}\r\n" for i in range(3))
                    ).encode("ascii")
                )
                time.sleep(0.02)
                tls.sendall(f"X-Pad-3: {big_val}\r\n".encode("ascii"))
                start, _ = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 431"), start)
            self.assertEqual(len(self.upstream.received), received_before)

            # 6. Malformed/superscript/giant upstream statuses and malformed/truncated upstream headers return 502.
            for bad_path in (
                "/bad-status-superscript",
                "/bad-status-huge",
                "/bad-upstream-header",
                "/bad-upstream-truncated",
            ):
                with self.subTest(bad_path=bad_path):
                    with self._open_tunnel("api.factory.ai") as tls:
                        reader = broker_server.BufferedReader(tls)
                        tls.sendall(
                            f"GET {bad_path} HTTP/1.1\r\n"
                            f"Host: api.factory.ai\r\n"
                            f"X-Api-Key: {self.session_token}\r\n\r\n".encode("ascii")
                        )
                        start, _ = broker_server.read_http_head(reader)
                        self.assertTrue(start.startswith("HTTP/1.1 502"), (bad_path, start))

        self.assertEqual(self.upstream.received[0]["headers"]["accept-encoding"], "identity")

    def cleans_remaining_networks_after_timeout_and_reports_scratch_errors(self):
        # 1. One network-removal timeout must not skip removing remaining owned networks.
        owner = "a" * 32
        b = InferenceBroker("img", "fk-up", docker="/bin/false", owner=owner, env={})
        b._container_attempted = False
        b._network_attempted = True
        b.scratch = Path(tempfile.mkdtemp(dir=self.root))
        rm_attempted = []

        net1, net2 = "1" * 12, "2" * 12

        def fake_run(argv, *args, **kwargs):
            if argv[1:3] == ["network", "ls"]:
                return 0, f"{net1}\n{net2}\n" if not rm_attempted else f"{net1}\n"
            if argv[1:3] == ["network", "rm"]:
                rm_attempted.append(argv[3])
                if argv[3] == net1:
                    raise subprocess.TimeoutExpired(argv, 30)
                return 0, ""
            return 0, ""

        with patch.object(broker, "run", side_effect=fake_run):
            with self.assertRaisesRegex(ValueError, "per-run internal broker network cleanup failed"):
                b.close()
        self.assertEqual(rm_attempted, [net1, net2])
        self.assertFalse(b.scratch.exists())

        # 2. Scratch deletion failure is reported instead of silently leaving ephemeral PKI behind.
        b2 = InferenceBroker("img", "fk-up", docker="/bin/false", owner=owner, env={})
        b2._container_attempted = False
        b2._network_attempted = False
        b2.scratch = Path(tempfile.mkdtemp(dir=self.root))
        (b2.scratch / "server.key").write_text("ephemeral")
        with patch.object(broker.shutil, "rmtree", side_effect=OSError("EACCES")):
            with self.assertRaisesRegex(ValueError, "scratch cleanup failed"):
                b2.close()
        self.assertTrue((b2.scratch / "server.key").exists())

        # 3. Fake broker honors BROKER_READY_FILE and fake inspect requires a registered container.
        import fake_broker_docker as fb
        froot = Path(tempfile.mkdtemp(dir=self.root))
        self.assertEqual(fb.handle_broker_inspect(froot, ["inspect", "missing-target"]), 1)
        state_dir = froot / "state"
        state_dir.mkdir()
        self.assertEqual(
            fb.handle_broker_create(
                froot,
                ["create", "--name", "b-missing-env", "--mount", f"type=bind,source={state_dir},target=/state"],
            ),
            0,
        )
        self.assertEqual(fb.handle_broker_start(froot, ["start", "b-missing-env"]), 1)
        self.assertEqual(
            fb.handle_broker_create(
                froot,
                [
                    "create", "--name", "b-mismatch",
                    "--env", "BROKER_READY_FILE=/other/ready",
                    "--mount", f"type=bind,source={state_dir},target=/state",
                ],
            ),
            0,
        )
        self.assertEqual(fb.handle_broker_start(froot, ["start", "b-mismatch"]), 1)
        self.assertEqual(fb.handle_broker_inspect(froot, ["inspect", "b-mismatch"]), 0)

    def enforces_host_isolation_network_policy_bind_host_and_connection_limit(self):
        # _verify_isolated_network rejects ordinary --internal bridges, IPv6, and host gateways.
        bad_payloads = [
            [{"Internal": False, "EnableIPv6": False, "Options": {"com.docker.network.bridge.inhibit_ipv4": "true"}, "IPAM": {"Config": []}}],
            [{"Internal": True, "EnableIPv6": False, "Options": {}, "IPAM": {"Config": []}}],
            [{"Internal": True, "EnableIPv6": True, "Options": {"com.docker.network.bridge.inhibit_ipv4": "true"}, "IPAM": {"Config": []}}],
            [{"Internal": True, "EnableIPv6": False, "Options": {"com.docker.network.bridge.inhibit_ipv4": "true"}, "IPAM": {"Config": [{"Gateway": "172.20.0.1"}]}}],
        ]
        for payload in bad_payloads:
            with patch.object(broker, "run", return_value=(0, json.dumps(payload))):
                with self.assertRaises(ValueError):
                    _verify_isolated_network("docker", "net-1", {})
        good = [{"Internal": True, "EnableIPv6": False, "Options": {"com.docker.network.bridge.inhibit_ipv4": "true"}, "IPAM": {"Config": [{"Subnet": "172.30.0.0/16"}]}}]
        with patch.object(broker, "run", return_value=(0, json.dumps(good))):
            _verify_isolated_network("docker", "net-1", {})

        # resolve_bind_address resolves worker-facing alias and retries transient DNS failure.
        self.assertEqual(broker_server.resolve_bind_address("127.0.0.1"), "127.0.0.1")
        with patch.object(broker_server.socket, "gethostbyname", side_effect=[OSError("retry"), "172.30.0.2"]):
            self.assertEqual(broker_server.resolve_bind_address("factory-broker"), "172.30.0.2")

        # Connection semaphore returns immediate 503 when saturated.
        small = broker_server.BrokerServer(
            ("127.0.0.1", 0), self.broker_cert, self.broker_key,
            ALLOWLIST, self.session_token, self.upstream_key,
        )
        small.conn_slots = threading.BoundedSemaphore(1)
        t = threading.Thread(target=small.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True)
        t.start()
        try:
            port = small.server_address[1]
            with socket.create_connection(("127.0.0.1", port), timeout=5.0) as held:
                held.settimeout(5.0)
                held.sendall(b"CONNECT api.factory.ai:443 HTTP/1.1\r\nHost: api.factory.ai:443\r\n\r\n")
                self.assertTrue(held.recv(512).startswith(b"HTTP/1.1 200"))
                with socket.create_connection(("127.0.0.1", port), timeout=5.0) as second:
                    second.settimeout(5.0)
                    resp = second.recv(512)
                    self.assertTrue(resp.startswith(b"HTTP/1.1 503"), resp)
        finally:
            self._stop_server(small, t, "one-slot broker")

        # Moving BROKER_ALIAS / BROKER_PORT updates worker args, broker create, and readiness together,
        # and worker_args() neutralizes lowercase no_proxy and alternate Docker proxy variables.
        with patch.object(broker, "BROKER_ALIAS", "custom-broker"), patch.object(broker, "BROKER_PORT", 4128):
            inst = InferenceBroker("img", self.upstream_key, docker="docker", owner="a" * 32)
            inst.ca_cert = self.broker_ca
            args = inst.worker_args()
            self.assertEqual(inst.proxy_url, "http://custom-broker:4128")
            for expected_env in (
                "HTTPS_PROXY=http://custom-broker:4128",
                "https_proxy=http://custom-broker:4128",
                "HTTP_PROXY=http://custom-broker:4128",
                "http_proxy=http://custom-broker:4128",
                "NO_PROXY=localhost,127.0.0.1",
                "no_proxy=localhost,127.0.0.1",
                "ALL_PROXY=",
                "all_proxy=",
                "FTP_PROXY=",
                "ftp_proxy=",
            ):
                self.assertIn(expected_env, args)
            self.assertIn("urllib.parse.urlparse(os.environ['HTTPS_PROXY'])", broker.PROBE_SCRIPT)

    def cleans_up_interrupted_network_and_container_creates_by_ownership_label(self):
        other = "9" * 32
        unrelated_net = {"name": f"crust-factory-net-{other}", "label": f"crust.factory.run={other}"}
        unrelated_ctr = {"name": f"crust-factory-broker-{other}", "label": f"crust.factory.run={other}"}
        list_filters = []

        def owner_label(argv):
            return next(argv[i + 1] for i, a in enumerate(argv) if a == "--label")

        def scoped(argv, items):
            self.assertIn("--filter", argv, f"unscoped listing in {argv!r}")
            flt = argv[argv.index("--filter") + 1]
            self.assertTrue(flt.startswith("label=crust.factory.run="), flt)
            list_filters.append(flt)
            label = flt[6:]
            return [key for key, info in items.items() if info["label"] == label]

        # Case 1: network create committed on daemon before client timed out -> close() removes it.
        created_nets = {"netother0000": dict(unrelated_net)}
        created_ctrs = {}

        def fake_run_net_timeout(argv, **_kwargs):
            if argv[1:3] == ["run", "--rm"]:
                return 0, ""
            if argv[1:3] == ["network", "create"]:
                created_nets["abcdef012345"] = {"name": argv[-1], "label": owner_label(argv)}
                raise subprocess.TimeoutExpired(argv, 30)
            if argv[1:3] == ["ps", "--all"]:
                return 0, "\n".join(scoped(argv, created_ctrs))
            if argv[1:3] == ["network", "ls"]:
                return 0, "\n".join(scoped(argv, created_nets))
            if argv[1:3] == ["network", "rm"]:
                created_nets.pop(argv[3], None)
                return 0, ""
            return 0, ""

        inst = InferenceBroker("img", self.upstream_key, docker="docker", owner="b" * 32)
        with (
            patch.object(broker, "mint_pki", return_value=(self.broker_ca, self.broker_cert, self.broker_key)),
            patch.object(broker, "run", side_effect=fake_run_net_timeout),
            patch("factorylib.quality.run", side_effect=fake_run_net_timeout),
        ):
            with self.assertRaises(subprocess.TimeoutExpired):
                inst.start()
            self.assertEqual(set(created_nets), {"netother0000", "abcdef012345"})
            inst.close()
            # The unrelated run's network survives; every listing was owner-scoped.
            self.assertEqual(created_nets, {"netother0000": unrelated_net})
            self.assertTrue(list_filters)
            self.assertEqual(set(list_filters), {f"label=crust.factory.run={'b' * 32}"})

        # Case 2: docker create committed on daemon before budget check raised -> close() removes both.
        created_nets = {"netother0000": dict(unrelated_net)}
        created_ctrs = {"ctrother00000": dict(unrelated_ctr)}
        list_filters.clear()

        def fake_run_ctr_timeout(argv, **_kwargs):
            if argv[1:3] == ["network", "create"]:
                created_nets["1234567890ab"] = {"name": argv[-1], "label": owner_label(argv)}
                return 0, ""
            if argv[1:3] == ["network", "inspect"]:
                return 0, json.dumps([{"Internal": True, "EnableIPv6": False, "Options": {"com.docker.network.bridge.inhibit_ipv4": "true"}, "IPAM": {"Config": []}}])
            if argv[1] == "create":
                created_ctrs["fedcba987654"] = {"name": inst2.container, "label": owner_label(argv)}
                raise ValueError("total runtime budget exhausted")
            if argv[1:3] == ["ps", "--all"]:
                return 0, "\n".join(scoped(argv, created_ctrs))
            if argv[1:3] == ["rm", "--force"]:
                for cid in argv[3:]:
                    created_ctrs.pop(cid, None)
                return 0, ""
            if argv[1:3] == ["network", "ls"]:
                return 0, "\n".join(scoped(argv, created_nets))
            if argv[1:3] == ["network", "rm"]:
                if any(key != "ctrother00000" for key in created_ctrs):
                    return 1, "active endpoints"
                created_nets.pop(argv[3], None)
                return 0, ""
            return 0, ""

        inst2 = InferenceBroker("img", self.upstream_key, docker="docker", owner="c" * 32)
        with (
            patch.object(broker, "mint_pki", return_value=(self.broker_ca, self.broker_cert, self.broker_key)),
            patch.object(broker, "run", side_effect=fake_run_ctr_timeout),
            patch("factorylib.quality.run", side_effect=fake_run_ctr_timeout),
        ):
            with self.assertRaises(ValueError):
                inst2.start()
            self.assertIn("fedcba987654", created_ctrs)
            self.assertIn("1234567890ab", created_nets)
            inst2.close()
            # The unrelated run's container and network survive; every listing was owner-scoped.
            self.assertEqual(created_ctrs, {"ctrother00000": unrelated_ctr})
            self.assertEqual(created_nets, {"netother0000": unrelated_net})
            self.assertTrue(list_filters)
            self.assertEqual(set(list_filters), {f"label=crust.factory.run={'c' * 32}"})

        # Case 3: interrupted mint_pki inside InferenceBroker.start() is reconciled by close().
        created_ctrs = {"ctrother00000": dict(unrelated_ctr)}
        list_filters.clear()

        def fake_run_pki_timeout(argv, **_kwargs):
            if argv[1:3] == ["run", "--rm"]:
                created_ctrs["abcdef000001"] = {"name": "pki", "label": owner_label(argv)}
                raise subprocess.TimeoutExpired(argv, 30)
            if argv[1:3] == ["ps", "--all"]:
                return 0, "\n".join(scoped(argv, created_ctrs))
            if argv[1:3] == ["rm", "--force"]:
                for cid in argv[3:]:
                    created_ctrs.pop(cid, None)
                return 0, ""
            return 0, ""

        inst3 = InferenceBroker("img", self.upstream_key, docker="docker", owner="d" * 32)
        with (
            patch.object(broker, "run", side_effect=fake_run_pki_timeout),
            patch("factorylib.quality.run", side_effect=fake_run_pki_timeout),
        ):
            with self.assertRaises(subprocess.TimeoutExpired):
                inst3.start()
            self.assertIn("abcdef000001", created_ctrs)
            inst3.close()
            self.assertEqual(created_ctrs, {"ctrother00000": unrelated_ctr})
            self.assertEqual(set(list_filters), {f"label=crust.factory.run={'d' * 32}"})

        # Case 4: verify_topology() surfaces sanitized cleanup failure alongside a failed probe.
        def fake_verify_run(argv, *args, **kwargs):
            if argv[1:3] == ["network", "create"]:
                return (0, "netid1234567\n")
            if "--name" in argv and argv[argv.index("--name") + 1].startswith("crust-factory-egress-target-"):
                return (0, "abcdef123456\n")
            if len(argv) >= 2 and argv[1] == "inspect":
                return (0, "172.17.0.99\n")
            if "--name" in argv and argv[argv.index("--name") + 1].startswith("crust-factory-egress-control-"):
                return (0, "egress-control: ok\n")
            return (1, "probe failed")

        with (
            patch.object(broker, "_host_probe_ips", return_value=["172.17.0.1"]),
            patch.object(InferenceBroker, "start", return_value=None),
            patch.object(InferenceBroker, "worker_env_overlay", return_value={"FACTORY_API_KEY": "fk-session-test"}),
            patch.object(InferenceBroker, "worker_args", return_value=[]),
            patch.object(broker, "run", side_effect=fake_verify_run),
            patch.object(InferenceBroker, "close", side_effect=ValueError("per-run internal broker network remains after cleanup")),
        ):
            with self.assertRaises(ValueError) as ctx:
                broker.verify_topology("img", docker="docker")
            msg = str(ctx.exception)
            self.assertIn("worker inference isolation topology probe failed", msg)
            self.assertIn("per-run internal broker network remains after cleanup", msg)
            self.assertNotIn("fk-probe-upstream-", msg)
            self.assertNotIn("fk-session-", msg)

    def rejects_malformed_decimal_fields_and_non_ascii_auth_cleanly(self):
        # Non-ASCII superscript digit and 5,000-digit CONNECT ports return HTTP 400 (never ValueError).
        for bad_port in (b"\xb2", b"4" * 5000):
            with socket.create_connection(("127.0.0.1", self.broker_port), timeout=5.0) as sock:
                sock.settimeout(5.0)
                sock.sendall(b"CONNECT api.factory.ai:" + bad_port + b" HTTP/1.1\r\nHost: api.factory.ai\r\n\r\n")
                resp = sock.recv(512)
                self.assertTrue(resp.startswith(b"HTTP/1.1 400"), resp)

        # Non-ASCII digit and 5,000-digit Content-Length inside tunnel return HTTP 400 cleanly.
        # Non-ASCII Authorization header returns HTTP 403 before any upstream connection.
        with self._patch_upstream():
            for bad_cl in (b"\xb2", b"9" * 5000):
                with self._open_tunnel("api.factory.ai") as tls:
                    reader = broker_server.BufferedReader(tls)
                    tls.sendall(
                        b"POST /v1/bad-cl HTTP/1.1\r\n"
                        b"Host: api.factory.ai\r\n"
                        + f"X-Api-Key: {self.session_token}\r\n".encode("ascii")
                        + b"Content-Length: " + bad_cl + b"\r\n\r\n"
                    )
                    start, _ = broker_server.read_http_head(reader)
                    self.assertTrue(start.startswith("HTTP/1.1 400"), start)

            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                tls.sendall(
                    b"GET /v1/non-ascii-auth HTTP/1.1\r\n"
                    b"Host: api.factory.ai\r\n"
                    b"Authorization: Bearer \xe9\xe9\r\n\r\n"
                )
                start, _ = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 403"), start)
        self.assertEqual(self.upstream.received, [])

    def completes_readiness_probe_when_connect_response_is_split_across_reads(self):
        server_ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        server_ctx.minimum_version = ssl.TLSVersion.TLSv1_2
        server_ctx.load_cert_chain(certfile=str(self.broker_cert), keyfile=str(self.broker_key))

        def run_probe_against_split_server(first_frags, second_frags, egress_target=None):
            srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
            srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            srv.bind(("127.0.0.1", 0))
            srv.listen(4)
            srv.settimeout(0.1)
            port = srv.getsockname()[1]
            if egress_target is None:
                # Bind after srv so the closed egress port is guaranteed distinct from the listener port.
                closed_sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
                closed_sock.bind(("127.0.0.1", 0))
                closed_port = closed_sock.getsockname()[1]
                closed_sock.close()
                egress_target = f"127.0.0.1:{closed_port}"
            stop = threading.Event()
            errors = []

            def serve():
                handled = 0
                deadline = time.monotonic() + 10.0
                try:
                    while handled < 2 and not stop.is_set() and time.monotonic() < deadline:
                        try:
                            conn, _ = srv.accept()
                        except socket.timeout:
                            continue
                        except OSError:
                            break
                        handled += 1
                        with conn:
                            conn.settimeout(5.0)
                            req = b""
                            while b"\r\n\r\n" not in req:
                                chunk = conn.recv(256)
                                if not chunk:
                                    break
                                req += chunk
                            if b"CONNECT example.com:443" in req:
                                for frag in first_frags:
                                    conn.sendall(frag)
                                    time.sleep(0.01)
                            else:
                                for frag in second_frags:
                                    conn.sendall(frag)
                                    time.sleep(0.01)
                                with server_ctx.wrap_socket(conn, server_side=True) as tls:
                                    tls.settimeout(2.0)
                                    try:
                                        tls.recv(16)
                                    except OSError:
                                        pass
                except BaseException as exc:
                    errors.append(exc)
                finally:
                    try:
                        srv.close()
                    except OSError:
                        pass

            worker = threading.Thread(target=serve, daemon=True)
            worker.start()
            env = {
                **os.environ,
                "FACTORY_API_KEY": f"{broker.SESSION_TOKEN_PREFIX}probe1234",
                "NODE_EXTRA_CA_CERTS": str(self.broker_ca),
                "HTTPS_PROXY": f"http://127.0.0.1:{port}",
                "PROBE_EGRESS_TARGET": egress_target,
                "PROBE_HOST_TARGETS": "",
            }
            try:
                res = subprocess.run(
                    [sys.executable, "-B", "-c", broker.PROBE_SCRIPT],
                    env=env, capture_output=True, text=True, timeout=15,
                )
            finally:
                stop.set()
                try:
                    srv.close()
                except OSError:
                    pass
                worker.join(timeout=5.0)
            self.assertFalse(worker.is_alive(), "split-response fixture thread remained blocked after probe exit")
            self.assertEqual(errors, [])
            return res

        # 1. Split 403 and split 200 (after status line, before terminating CRLFCRLF) succeed cleanly.
        res = run_probe_against_split_server(
            (b"HTTP/1.1 ", b"403 Forbidden\r\n", b"Content-Length: 4\r\n\r\n", b"deny"),
            (b"HTTP/1.1 200", b" Connection", b" Established\r\n", b"X-Proxy: ok\r\n", b"\r\n"),
        )
        self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
        self.assertIn("broker-isolation: ok", res.stdout)

        # 2. Early probe exit before the second connection still terminates the bounded listener cleanly.
        early = run_probe_against_split_server(
            (b"HTTP/1.1 500 Internal Error\r\n\r\n",),
            (b"HTTP/1.1 200 Connection Established\r\n\r\n",),
        )
        self.assertEqual(early.returncode, 5)

        # 3. Reachable PROBE_EGRESS_TARGET fails the probe with exit 4 (unrestricted network regression).
        live_target = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        live_target.bind(("127.0.0.1", 0))
        live_target.listen(4)
        self.addCleanup(live_target.close)
        unrestricted = run_probe_against_split_server(
            (b"HTTP/1.1 403 Forbidden\r\n\r\n",),
            (b"HTTP/1.1 200 Connection Established\r\n\r\n",),
            f"127.0.0.1:{live_target.getsockname()[1]}",
        )
        self.assertEqual(unrestricted.returncode, 4)

    def fails_bounded_server_teardown_promptly_when_serving_thread_stalls(self):
        release = threading.Event()

        class StalledServer:
            def shutdown(self):
                release.wait(timeout=5.0)

            def server_close(self):
                pass

        stalled = threading.Thread(target=release.wait, kwargs={"timeout": 5.0}, daemon=True)
        stalled.start()
        started = time.monotonic()
        try:
            with self.assertRaisesRegex(AssertionError, "stalled-fixture server did not shut down"):
                self._stop_server(StalledServer(), stalled, "stalled-fixture", timeout=0.15)
            elapsed = time.monotonic() - started
            self.assertLess(elapsed, 1.0)
        finally:
            release.set()
            stalled.join(timeout=2.0)


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(
        FactoryBrokerTests(name) for name in dir(FactoryBrokerTests)
        if name.startswith(("mints_", "rejects_", "completes_", "swaps_", "relays_", "enforces_", "cleans_", "reconnects_", "fails_"))
    )


if __name__ == "__main__":
    unittest.main()
