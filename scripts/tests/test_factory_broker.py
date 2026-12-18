"""Offline TLS and protocol tests for the per-run HTTPS CONNECT inference broker."""

import http.client
import json
import os
from pathlib import Path
import socket
import socketserver
import ssl
import sys
import tempfile
import threading
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from factorylib import broker_server  # noqa: E402
from factorylib.broker import ALLOWLIST, mint_pki  # noqa: E402


class _UpstreamHandler(socketserver.BaseRequestHandler):
    """Minimal TLS HTTP/1.1 upstream fixture that records headers/bodies and supports SSE."""

    def handle(self):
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
                mode, length = broker_server.parse_framing(headers, is_request=True)
                body = b""
                if mode == "length" and length:
                    body = reader.read_exact(length)
                elif mode == "chunked":
                    chunks = []
                    while True:
                        size = int(reader.read_line().split(b";", 1)[0].strip(), 16)
                        if size == 0:
                            while reader.read_line():
                                pass
                            break
                        chunks.append(reader.read_exact(size))
                        reader.read_exact(2)
                    body = b"".join(chunks)
                self.server.received.append({
                    "start": start,
                    "headers": {k.lower(): v for k, v in headers},
                    "body": body.decode("utf-8", errors="replace"),
                })
                if path == "/sse-reflect":
                    # Reflect upstream secret split across two SSE chunks AND in a header.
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
                else:
                    payload = json.dumps({"ok": True, "path": path}).encode("utf-8")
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
        self.session_token = "fk-session-0123456789abcdef0123456789abcdef"
        self.upstream_key = "fk-upstream-real-secret-998877665544332211"
        self.broker_ca, self.broker_cert, self.broker_key = mint_pki(self.root / "broker-pki")
        self.up_ca, self.up_cert, self.up_key = mint_pki(self.root / "upstream-pki")
        self.upstream = _UpstreamServer(self.up_cert, self.up_key, self.upstream_key)
        self.up_thread = threading.Thread(target=self.upstream.serve_forever, daemon=True)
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
        self.broker_thread = threading.Thread(target=self.broker.serve_forever, daemon=True)
        self.broker_thread.start()
        self.addCleanup(self._stop_broker)
        self.broker_port = self.broker.server_address[1]
        self.upstream_port = self.upstream.server_address[1]

    def _stop_upstream(self):
        self.upstream.shutdown()
        self.upstream.server_close()

    def _stop_broker(self):
        self.broker.shutdown()
        self.broker.server_close()

    def _patch_upstream(self):
        real_create = socket.create_connection

        def redirect(address, *args, **kwargs):
            host, port = address
            if address == ("127.0.0.1", self.broker_port):
                return real_create(address, *args, **kwargs)
            if host in ALLOWLIST and port == 443:
                return real_create(("127.0.0.1", self.upstream_port), *args, **kwargs)
            raise AssertionError(f"unexpected upstream connection to {address!r}")

        return patch.multiple(
            broker_server.socket,
            create_connection=redirect,
        )

    def _open_tunnel(self, host="api.factory.ai"):
        sock = socket.create_connection(("127.0.0.1", self.broker_port), timeout=5.0)
        sock.settimeout(5.0)
        sock.sendall(f"CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n\r\n".encode("ascii"))
        resp = sock.recv(512)
        self.assertTrue(resp.startswith(b"HTTP/1.1 200"), resp)
        ctx = ssl.create_default_context(cafile=str(self.broker_ca))
        return ctx.wrap_socket(sock, server_hostname=host)

    def mints_ephemeral_pki_without_leaving_the_ca_private_key(self):
        pki = self.root / "check-pki"
        ca, cert, key = mint_pki(pki)
        self.assertTrue(ca.is_file())
        self.assertTrue(cert.is_file())
        self.assertTrue(key.is_file())
        self.assertFalse((pki / "ca.key").exists())
        self.assertEqual(key.stat().st_mode & 0o777, 0o600)

    def rejects_non_connect_non_allowlisted_hosts_and_non_443_ports(self):
        cases = [
            (b"GET http://api.factory.ai/ HTTP/1.1\r\nHost: api.factory.ai\r\n\r\n", b"HTTP/1.1 405"),
            (b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n", b"HTTP/1.1 403"),
            (b"CONNECT api.factory.ai:80 HTTP/1.1\r\nHost: api.factory.ai:80\r\n\r\n", b"HTTP/1.1 403"),
            (b"CONNECT evil.api.factory.ai:443 HTTP/1.1\r\nHost: evil.api.factory.ai:443\r\n\r\n", b"HTTP/1.1 403"),
            (b"CONNECT 127.0.0.1:443 HTTP/1.1\r\nHost: 127.0.0.1:443\r\n\r\n", b"HTTP/1.1 403"),
        ]
        for wire, expected in cases:
            with self.subTest(expected=expected, wire=wire[:40]):
                with socket.create_connection(("127.0.0.1", self.broker_port), timeout=5.0) as s:
                    s.settimeout(5.0)
                    s.sendall(wire)
                    resp = s.recv(512)
                    self.assertTrue(resp.startswith(expected), resp)
        self.assertEqual(self.upstream.received, [])

    def completes_allowlisted_tls_handshake_without_touching_upstream(self):
        with self._open_tunnel("prem.eu.factory.ai") as tls:
            self.assertEqual(tls.version()[:3], "TLS")
        self.assertEqual(self.upstream.received, [])

    def rejects_host_mismatch_and_request_smuggling_inside_the_tunnel(self):
        with self._open_tunnel("api.factory.ai") as tls:
            tls.sendall(b"GET /v1/models HTTP/1.1\r\nHost: evil.example\r\n\r\n")
            self.assertTrue(tls.recv(512).startswith(b"HTTP/1.1 403"))
        with self._open_tunnel("api.factory.ai") as tls:
            tls.sendall(
                b"POST /v1/messages HTTP/1.1\r\nHost: api.factory.ai\r\n"
                b"Content-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"
            )
            self.assertTrue(tls.recv(512).startswith(b"HTTP/1.1 400"))
        self.assertEqual(self.upstream.received, [])

    def swaps_only_verified_session_token_in_auth_headers_and_redacts_reflections(self):
        with patch.dict(os.environ, {"SSL_CERT_FILE": str(self.up_ca)}), self._patch_upstream():
            with self._open_tunnel("api.factory.ai") as tls:
                reader = broker_server.BufferedReader(tls)
                # 1. Valid Bearer token + session token echoed in custom header & body (must NOT swap non-auth!)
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
                self.assertEqual(json.loads(reader.read_exact(cl))["ok"], True)

                # 2. Keep-alive second request: wrong auth token must NOT inject upstream key
                tls.sendall(
                    b"GET /v1/wrong HTTP/1.1\r\n"
                    b"Host: api.factory.ai\r\n"
                    b"X-Api-Key: fk-wrong-token\r\n\r\n"
                )
                start, headers = broker_server.read_http_head(reader)
                self.assertTrue(start.startswith("HTTP/1.1 200"), start)
                cl = int(dict((k.lower(), v) for k, v in headers)["content-length"])
                reader.read_exact(cl)

                # 3. Keep-alive third request: valid X-Api-Key + chunked SSE response reflecting upstream key
                tls.sendall(
                    f"POST /sse-reflect HTTP/1.1\r\n"
                    f"Host: api.factory.ai\r\n"
                    f"X-Api-Key: {self.session_token}\r\n"
                    f"Transfer-Encoding: chunked\r\n"
                    f"Connection: close\r\n\r\n"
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
                    sse_chunks.append(reader.read_exact(size))
                    self.assertEqual(reader.read_exact(2), b"\r\n")
                sse_body = b"".join(sse_chunks).decode("utf-8")
                self.assertNotIn(self.upstream_key, sse_body)
                self.assertIn("*" * len(self.upstream_key), sse_body)

        self.assertEqual(len(self.upstream.received), 3)
        req1, req2, req3 = self.upstream.received
        self.assertEqual(req1["headers"]["authorization"], f"Bearer {self.upstream_key}")
        self.assertEqual(req1["headers"]["x-custom-echo"], self.session_token)
        self.assertNotIn(self.upstream_key, req1["start"])
        self.assertNotIn(self.upstream_key, req1["body"])
        self.assertEqual(req2["headers"]["x-api-key"], "fk-wrong-token")
        self.assertEqual(req3["headers"]["x-api-key"], self.upstream_key)
        self.assertEqual(req3["body"], "{}")


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(
        FactoryBrokerTests(name) for name in dir(FactoryBrokerTests)
        if name.startswith(("mints_", "rejects_", "completes_", "swaps_"))
    )


if __name__ == "__main__":
    unittest.main()
