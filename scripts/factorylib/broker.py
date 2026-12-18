"""Per-run inference broker lifecycle, ephemeral PKI, and topology verification."""

import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import tempfile
import time
import uuid

from .process import run


SECRETS = ("GH_TOKEN", "GITHUB_TOKEN", "FACTORY_API_KEY", "PIPELINE_GH_TOKEN")
ROOT = Path(__file__).resolve().parents[2]
BROKER_SCRIPT = ROOT / "scripts/factorylib/broker_server.py"
ALLOWLIST = (
    "api.factory.ai",
    "api.eu.factory.ai",
    "prem.factory.ai",
    "prem.eu.factory.ai",
)
BROKER_ALIAS = "factory-broker"
BROKER_PORT = 3128
CA_MOUNT_TARGET = "/run/factory-broker/ca.pem"
READY_TIMEOUT_SECONDS = 15.0

PROBE_SCRIPT = """import os, socket, ssl, sys
token = os.environ.get('FACTORY_API_KEY', '')
if not token.startswith('fk-session-'):
    sys.exit(2)
ca = os.environ.get('NODE_EXTRA_CA_CERTS', '')
if not ca or not os.path.isfile(ca) or os.path.exists('/run/factory-broker/server.key'):
    sys.exit(3)
try:
    sock = socket.create_connection(('192.0.2.1', 443), timeout=1.0)
    sock.close()
    sys.exit(4)
except OSError:
    pass
sock = socket.create_connection(('factory-broker', 3128), timeout=5.0)
sock.settimeout(5.0)
sock.sendall(b'CONNECT example.com:443 HTTP/1.1\\r\\nHost: example.com:443\\r\\n\\r\\n')
resp = sock.recv(512)
sock.close()
if not resp.startswith((b'HTTP/1.1 403', b'HTTP/1.0 403')):
    sys.exit(5)
sock = socket.create_connection(('factory-broker', 3128), timeout=5.0)
sock.settimeout(5.0)
sock.sendall(b'CONNECT api.factory.ai:443 HTTP/1.1\\r\\nHost: api.factory.ai:443\\r\\n\\r\\n')
resp = sock.recv(512)
if not resp.startswith((b'HTTP/1.1 200', b'HTTP/1.0 200')):
    sock.close()
    sys.exit(6)
ctx = ssl.create_default_context(cafile=ca)
tls = ctx.wrap_socket(sock, server_hostname='api.factory.ai')
tls.close()
print('broker-isolation: ok')
"""


def _base_docker_env(env=None):
    source = os.environ if env is None else env
    return {
        key: source[key]
        for key in ("PATH", "HOME", "DOCKER_HOST", "DOCKER_CONFIG")
        if key in source and key not in SECRETS
    }


def _openssl_bin(env=None):
    source = os.environ if env is None else env
    return source.get("FACTORY_OPENSSL_BIN", "openssl")


def mint_pki(pki_dir, hosts=ALLOWLIST, budget=None, env=None):
    """Mint an ephemeral per-run CA and SAN leaf cert, then discard ca.key."""
    openssl = shutil.which(_openssl_bin(env))
    if not openssl:
        raise ValueError("openssl binary is required to mint ephemeral broker certificates")
    pki = Path(pki_dir)
    pki.mkdir(parents=True, exist_ok=True)
    os.chmod(pki, 0o700)
    ca_key = pki / "ca.key"
    ca_pem = pki / "ca.pem"
    server_key = pki / "server.key"
    server_pem = pki / "server.pem"
    clean_env = _base_docker_env(env)
    san = ",".join(f"DNS:{host}" for host in hosts)
    commands = [
        [openssl, "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
         "-nodes", "-keyout", str(ca_key), "-out", str(ca_pem), "-sha256", "-days", "1",
         "-subj", "/CN=Crust Factory Ephemeral Broker CA",
         "-addext", "basicConstraints=critical,CA:TRUE,pathlen:0",
         "-addext", "keyUsage=critical,keyCertSign,cRLSign"],
        [openssl, "req", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
         "-nodes", "-keyout", str(server_key), "-out", str(server_pem),
         "-CA", str(ca_pem), "-CAkey", str(ca_key), "-sha256", "-days", "1",
         "-subj", f"/CN={hosts[0]}",
         "-addext", "basicConstraints=critical,CA:FALSE",
         "-addext", "keyUsage=critical,digitalSignature",
         "-addext", "extendedKeyUsage=serverAuth",
         "-addext", f"subjectAltName={san}"],
    ]
    try:
        for argv in commands:
            code, _ = run(argv, env=clean_env, timeout=30, budget=budget)
            if code:
                raise ValueError("failed to mint ephemeral broker PKI")
        os.chmod(server_key, 0o600)
        os.chmod(ca_pem, 0o644)
        os.chmod(server_pem, 0o644)
    finally:
        for artifact in (ca_key, pki / "ca.srl"):
            try:
                artifact.unlink()
            except FileNotFoundError:
                pass
    return ca_pem, server_pem, server_key


class InferenceBroker:
    """Controller-owned per-run HTTPS CONNECT broker on an isolated internal network."""

    def __init__(self, image, upstream_key, docker=None, owner=None, env=None, budget=None):
        if not upstream_key:
            raise ValueError("inference broker requires an upstream inference key")
        self.image = image
        self.upstream_key = upstream_key
        self.env = _base_docker_env(env)
        self.docker = docker or (os.environ if env is None else env).get("FACTORY_DOCKER_BIN", "docker")
        self.owner = owner or uuid.uuid4().hex
        self.budget = budget
        self.network = f"crust-factory-net-{self.owner}"
        self.container = f"crust-factory-broker-{self.owner}"
        self.session_token = f"fk-session-{secrets.token_hex(24)}"
        self.proxy_url = f"http://{BROKER_ALIAS}:{BROKER_PORT}"
        self.scratch = None
        self.ca_cert = None
        self.server_cert = None
        self.server_key = None
        self.state_dir = None
        self._network_created = False
        self._container_created = False

    def worker_args(self):
        """Docker flags that wire a worker solely to this broker on the internal network."""
        if not self.ca_cert:
            raise ValueError("inference broker is not started")
        return [
            "--network", self.network,
            "--label", f"crust.factory.run={self.owner}",
            "--env", f"HTTPS_PROXY={self.proxy_url}",
            "--env", f"https_proxy={self.proxy_url}",
            "--env", f"HTTP_PROXY={self.proxy_url}",
            "--env", f"http_proxy={self.proxy_url}",
            "--env", "NO_PROXY=localhost,127.0.0.1",
            "--env", f"NODE_EXTRA_CA_CERTS={CA_MOUNT_TARGET}",
            "--env", f"FACTORY_EXTRA_CA_CERTS={CA_MOUNT_TARGET}",
            "--env", f"SSL_CERT_FILE={CA_MOUNT_TARGET}",
            "--env", "FACTORY_API_KEY",
            "--mount", f"type=bind,source={self.ca_cert},target={CA_MOUNT_TARGET},readonly",
        ]

    def worker_env_overlay(self):
        """Environment passed to the worker Docker client: only the disposable session token."""
        return {"FACTORY_API_KEY": self.session_token}

    def start(self):
        self.scratch = Path(tempfile.mkdtemp(
            prefix=f"crust-broker-{self.owner[:8]}-",
            dir=os.environ.get("FACTORY_SCRATCH_DIR"),
        ))
        os.chmod(self.scratch, 0o700)
        self.state_dir = self.scratch / "state"
        self.state_dir.mkdir(mode=0o700)
        self.ca_cert, self.server_cert, self.server_key = mint_pki(
            self.scratch / "pki", hosts=ALLOWLIST, budget=self.budget, env=self.env
        )
        code, _ = run(
            [self.docker, "network", "create", "--internal",
             "--label", f"crust.factory.run={self.owner}", self.network],
            env=self.env, timeout=30, budget=self.budget,
        )
        if code:
            raise ValueError("failed to create per-run internal broker network")
        self._network_created = True

        code, output = run(
            [self.docker, "network", "inspect", "--format", "{{.Internal}}", self.network],
            env=self.env, timeout=15, budget=self.budget,
        )
        if code or output.strip().lower() != "true":
            raise ValueError("per-run broker network is not enforced as internal")

        broker_env = {
            **self.env,
            "FACTORY_API_KEY": self.upstream_key,
            "BROKER_SESSION_TOKEN": self.session_token,
        }
        create_argv = [
            self.docker, "create", "--pull", "never",
            "--name", self.container,
            "--label", f"crust.factory.run={self.owner}",
            "--read-only", "--cap-drop", "ALL", "--security-opt", "no-new-privileges:true",
            "--pids-limit", "128", "--memory", "256m", "--cpus", "1",
            "--user", f"{os.getuid()}:{os.getgid()}",
            "--tmpfs", "/tmp:rw,nosuid,nodev,size=64m,mode=1777",
            "--env", "FACTORY_API_KEY",
            "--env", "BROKER_SESSION_TOKEN",
            "--env", f"BROKER_ALLOWLIST={','.join(ALLOWLIST)}",
            "--env", f"BROKER_PORT={BROKER_PORT}",
            "--env", "BROKER_CERT=/run/factory-broker/server.pem",
            "--env", "BROKER_KEY=/run/factory-broker/server.key",
            "--env", "BROKER_READY_FILE=/run/factory-broker-state/ready",
            "--mount", f"type=bind,source={BROKER_SCRIPT.resolve()},target=/opt/broker/broker_server.py,readonly",
            "--mount", f"type=bind,source={self.server_cert},target=/run/factory-broker/server.pem,readonly",
            "--mount", f"type=bind,source={self.server_key},target=/run/factory-broker/server.key,readonly",
            "--mount", f"type=bind,source={self.state_dir},target=/run/factory-broker-state",
            "--entrypoint", "python3", self.image, "-B", "/opt/broker/broker_server.py",
        ]
        code, _ = run(create_argv, env=broker_env, timeout=30, budget=self.budget)
        if code:
            raise ValueError("failed to create per-run inference broker container")
        self._container_created = True

        code, _ = run(
            [self.docker, "network", "connect", "--alias", BROKER_ALIAS,
             self.network, self.container],
            env=self.env, timeout=30, budget=self.budget,
        )
        if code:
            raise ValueError("failed to connect inference broker to internal network")

        code, _ = run(
            [self.docker, "start", self.container],
            env=self.env, timeout=30, budget=self.budget,
        )
        if code:
            raise ValueError("failed to start per-run inference broker container")

        ready = self.state_dir / "ready"
        deadline = time.monotonic() + READY_TIMEOUT_SECONDS
        while not ready.exists():
            if time.monotonic() >= deadline:
                raise ValueError("per-run inference broker did not become ready in time")
            if self.budget is not None:
                self.budget.remaining(1.0)
            time.sleep(0.05)
        return self

    def close(self):
        from .quality import remove_owned_containers
        errors = []
        if self._container_created:
            try:
                remove_owned_containers(self.docker, self.owner, env=self.env)
                self._container_created = False
            except (ValueError, OSError, subprocess.TimeoutExpired) as err:
                errors.append(str(err))
        if self._network_created:
            try:
                code, _ = run(
                    [self.docker, "network", "rm", self.network],
                    env=self.env, timeout=30,
                )
                if code:
                    errors.append("per-run internal broker network cleanup failed")
                else:
                    self._network_created = False
            except (OSError, subprocess.TimeoutExpired) as err:
                errors.append(str(err))
        if self.scratch and self.scratch.exists():
            shutil.rmtree(self.scratch, ignore_errors=True)
        if errors:
            raise ValueError("; ".join(errors))

    def __enter__(self):
        try:
            return self.start()
        except BaseException:
            try:
                self.close()
            except ValueError:
                pass
            raise

    def __exit__(self, exc_type, _exc, _tb):
        if exc_type is None:
            self.close()
        else:
            try:
                self.close()
            except ValueError:
                pass


def verify_topology(image, docker=None, budget=None, env=None):
    """Verify broker key isolation, internal network, and allowlist without a model request."""
    upstream_sentinel = f"fk-probe-upstream-{secrets.token_hex(12)}"
    clean_env = _base_docker_env(env)
    docker_bin = docker or (os.environ if env is None else env).get("FACTORY_DOCKER_BIN", "docker")
    owner = uuid.uuid4().hex
    probe_name = f"crust-factory-broker-probe-{owner}"
    broker = InferenceBroker(
        image, upstream_sentinel, docker=docker_bin, owner=owner, env=clean_env, budget=budget
    )
    started = False
    probe_ran = False
    passed = False
    try:
        broker.start()
        started = True
        probe_env = {**clean_env, **broker.worker_env_overlay()}
        argv = [
            docker_bin, "run", "--rm", "--pull", "never",
            "--name", probe_name,
            "--read-only", "--cap-drop", "ALL", "--security-opt", "no-new-privileges:true",
            "--pids-limit", "128", "--memory", "256m", "--cpus", "1",
            "--user", f"{os.getuid()}:{os.getgid()}",
            "--tmpfs", "/tmp:rw,nosuid,nodev,size=64m,mode=1777",
            *broker.worker_args(),
            "--entrypoint", "python3", image, "-B", "-c", PROBE_SCRIPT,
        ]
        probe_ran = True
        code, output = run(argv, env=probe_env, timeout=45, budget=budget)
        if upstream_sentinel in output:
            raise ValueError("probe output contained synthetic upstream sentinel")
        if code != 0 or "broker-isolation: ok" not in output.splitlines():
            raise ValueError("worker inference isolation topology probe failed")
        passed = True
    finally:
        cleanup_error = None
        if probe_ran or started or broker._network_created or broker._container_created or broker.scratch:
            # Ensure probe container is also removed if started before broker.close().
            if probe_ran:
                broker._container_created = True
            try:
                broker.close()
            except ValueError as err:
                cleanup_error = str(err)
        if cleanup_error and passed:
            raise ValueError(cleanup_error)
