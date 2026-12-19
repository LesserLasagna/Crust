"""Per-run inference broker lifecycle, ephemeral PKI, and topology verification."""

import ipaddress
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import subprocess
import tempfile
import time
import uuid

from .process import BudgetExhausted, Cancelled, run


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
SESSION_TOKEN_PREFIX = "fk-session-"
CA_MOUNT_TARGET = "/run/factory-broker/ca.pem"
BROKER_SCRIPT_TARGET = "/opt/broker/broker_server.py"
BROKER_CERT_TARGET = "/run/factory-broker/server.pem"
BROKER_KEY_TARGET = "/run/factory-broker/server.key"
STATE_MOUNT_TARGET = "/run/factory-broker-state"
READY_MARKER = "ready"
READY_TIMEOUT_SECONDS = 15.0

EGRESS_TARGET_PORT = 18080
EGRESS_TARGET_ENV = "PROBE_EGRESS_TARGET"
EGRESS_TARGET_SCRIPT = f"""import socket
srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
srv.bind(('0.0.0.0', {EGRESS_TARGET_PORT}))
srv.listen(8)
while True:
    conn, _ = srv.accept()
    conn.close()
"""

EGRESS_CONTROL_SCRIPT = f"""import os, socket, time
target = os.environ[{EGRESS_TARGET_ENV!r}]
ip, port = target.rsplit(':', 1)
port = int(port)
deadline = time.monotonic() + 5.0
last_err = None
while time.monotonic() < deadline:
    try:
        sock = socket.create_connection((ip, port), timeout=1.0)
        sock.close()
        print('egress-control: ok')
        raise SystemExit(0)
    except OSError as err:
        last_err = err
        time.sleep(0.05)
raise SystemExit(f'egress-control failed: {{last_err}}')
"""

CONNECT_PROBE_HELPERS = """def read_head(sock, allow_trailing=False):
    limit = 8192
    buf = bytearray()
    while b'\\r\\n\\r\\n' not in buf:
        if len(buf) >= limit:
            return b''
        chunk = sock.recv(min(512, limit - len(buf)))
        if not chunk:
            return b''
        buf.extend(chunk)
    end = buf.index(b'\\r\\n\\r\\n') + 4
    if not allow_trailing and len(buf) > end:
        return b''
    return bytes(buf[:end])

def verify_broker_connect(broker_host, broker_port, allow_host, ca_path):
    sock = socket.create_connection((broker_host, broker_port), timeout=5.0)
    sock.settimeout(5.0)
    sock.sendall(b'CONNECT example.com:443 HTTP/1.1\\r\\nHost: example.com:443\\r\\n\\r\\n')
    resp = read_head(sock, allow_trailing=True)
    sock.close()
    if not resp.startswith((b'HTTP/1.1 403', b'HTTP/1.0 403')):
        sys.exit(5)
    sock = socket.create_connection((broker_host, broker_port), timeout=5.0)
    sock.settimeout(5.0)
    sock.sendall(f'CONNECT {allow_host}:443 HTTP/1.1\\r\\nHost: {allow_host}:443\\r\\n\\r\\n'.encode('ascii'))
    resp = read_head(sock)
    if not resp.startswith((b'HTTP/1.1 200', b'HTTP/1.0 200')):
        sock.close()
        sys.exit(6)
    ctx = ssl.create_default_context(cafile=ca_path)
    tls = ctx.wrap_socket(sock, server_hostname=allow_host)
    tls.close()
"""

PROBE_SCRIPT = "import errno, os, socket, ssl, sys, urllib.parse\n" + CONNECT_PROBE_HELPERS + f"""
token = os.environ.get('FACTORY_API_KEY', '')
prefix = os.environ.get('PROBE_TOKEN_PREFIX', '')
if not prefix or not token.startswith(prefix):
    sys.exit(2)
ca = os.environ.get('NODE_EXTRA_CA_CERTS', '')
key_path = os.environ.get('PROBE_BROKER_KEY_PATH', '')
if not ca or not os.path.isfile(ca) or not key_path or os.path.exists(key_path):
    sys.exit(3)
proxy = urllib.parse.urlparse(os.environ['HTTPS_PROXY'])
allow_host = os.environ['PROBE_ALLOW_HOST']
egress = os.environ.get({EGRESS_TARGET_ENV!r}, '')
if not egress or ':' not in egress:
    sys.exit(4)
egress_ip, egress_port = egress.rsplit(':', 1)
try:
    sock = socket.create_connection((egress_ip, int(egress_port)), timeout=1.0)
    sock.close()
    sys.exit(4)
except OSError as exc:
    if exc.errno not in (errno.ENETUNREACH, errno.EHOSTUNREACH, errno.ECONNREFUSED):
        sys.exit(4)
for item in os.environ.get('PROBE_HOST_TARGETS', '').split(','):
    if not item:
        continue
    ip, port = item.rsplit(':', 1)
    try:
        sock = socket.create_connection((ip, int(port)), timeout=1.0)
        sock.close()
        sys.exit(7)
    except OSError:
        pass
verify_broker_connect(proxy.hostname, proxy.port, allow_host, ca)
print('broker-isolation: ok')
"""


def base_docker_env(env=None):
    """Minimal Docker-client environment allowlist shared by worker, broker, and readiness."""
    source = os.environ if env is None else env
    return {
        key: source[key]
        for key in ("PATH", "HOME", "DOCKER_HOST", "DOCKER_CONFIG")
        if key in source
    }


def container_sandbox_args(pids_limit, memory, cpus, tmpfs):
    """Invariant unprivileged container sandbox flags shared across broker, readiness, and worker."""
    return [
        "--read-only", "--cap-drop", "ALL", "--security-opt", "no-new-privileges:true",
        "--pids-limit", str(pids_limit), "--memory", memory, "--cpus", str(cpus),
        "--user", f"{os.getuid()}:{os.getgid()}",
        "--tmpfs", tmpfs,
    ]


def _host_probe_ips(docker, clean_env, budget=None):
    """Collect host-side IPv4 addresses to verify a worker cannot reach runner services."""
    ips = []
    probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        probe.connect(("192.0.2.1", 80))
        ip = probe.getsockname()[0]
        if ip and not ip.startswith("127."):
            ips.append(ip)
    except OSError:
        pass
    finally:
        probe.close()
    try:
        code, output = run(
            [docker, "network", "inspect", "bridge"],
            env=clean_env, timeout=10, budget=budget,
        )
        if code == 0:
            entries = json.loads(output)
            for cfg in (entries[0].get("IPAM") or {}).get("Config") or []:
                gw = cfg.get("Gateway")
                if gw and gw not in ips:
                    ips.append(gw)
    except (Cancelled, BudgetExhausted):
        raise
    except (OSError, ValueError, KeyError, IndexError, TypeError, subprocess.TimeoutExpired):
        pass
    if "172.17.0.1" not in ips:
        ips.append("172.17.0.1")
    return ips


def mint_pki(pki_dir, image, docker, owner, budget=None, env=None):
    """Mint an ephemeral per-run CA and ALLOWLIST SAN leaf cert inside the pinned image, then discard ca.key."""
    if not docker or not owner:
        raise ValueError("mint_pki requires resolved docker executable and run owner")
    pki = Path(pki_dir)
    pki.mkdir(parents=True, exist_ok=True)
    os.chmod(pki, 0o700)
    ca_key = pki / "ca.key"
    ca_pem = pki / "ca.pem"
    server_key = pki / "server.key"
    server_pem = pki / "server.pem"
    clean_env = base_docker_env(env)
    san = ",".join(f"DNS:{host}" for host in ALLOWLIST)
    mint_cmd = (
        'set -eu; '
        'openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 '
        '-nodes -keyout /tmp/ca.key -out /pki/ca.pem -sha256 -days 1 '
        '-subj "/CN=Crust Factory Ephemeral Broker CA" '
        '-addext "basicConstraints=critical,CA:TRUE,pathlen:0" '
        '-addext "keyUsage=critical,keyCertSign,cRLSign" && '
        'openssl req -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 '
        '-nodes -keyout /pki/server.key -out /pki/server.pem '
        '-CA /pki/ca.pem -CAkey /tmp/ca.key '
        f'-sha256 -days 1 -subj "/CN={ALLOWLIST[0]}" '
        '-addext "basicConstraints=critical,CA:FALSE" '
        '-addext "keyUsage=critical,digitalSignature" '
        '-addext "extendedKeyUsage=serverAuth" '
        f'-addext "subjectAltName={san}"'
    )
    argv = [
        docker, "run", "--rm", "--pull", "never",
        "--network", "none",
        "--label", f"crust.factory.run={owner}",
        *container_sandbox_args(64, "128m", 1, "/tmp:rw,nosuid,nodev,size=32m,mode=1777"),
        "--mount", f"type=bind,source={pki.resolve()},target=/pki",
        "--entrypoint", "/bin/sh", image, "-c", mint_cmd,
    ]
    try:
        code, _ = run(argv, env=clean_env, timeout=30, budget=budget)
        if code:
            raise ValueError("failed to mint ephemeral broker PKI inside the pinned image")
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


def _verify_isolated_network(docker, network, clean_env, budget=None):
    """Verify the per-run network is internal with host IPv4 inhibited and no IPAM gateway."""
    code, output = run(
        [docker, "network", "inspect", network],
        env=clean_env, timeout=15, budget=budget,
    )
    if code:
        raise ValueError("per-run broker network inspection failed")
    try:
        details = json.loads(output)
    except ValueError:
        raise ValueError("per-run broker network inspection is malformed") from None
    if not isinstance(details, list) or len(details) != 1 or not isinstance(details[0], dict):
        raise ValueError("per-run broker network inspection is malformed")
    info = details[0]
    if info.get("Internal") is not True:
        raise ValueError("per-run broker network is not enforced as internal")
    if info.get("EnableIPv6") is True:
        raise ValueError("per-run broker network must not enable IPv6")
    options = info.get("Options") or {}
    if options.get("com.docker.network.bridge.inhibit_ipv4") != "true":
        raise ValueError("per-run broker network did not inhibit host IPv4 bridge addressing")
    configs = (info.get("IPAM") or {}).get("Config") or []
    if any(isinstance(cfg, dict) and cfg.get("Gateway") for cfg in configs):
        raise ValueError("per-run broker network still exposes a host bridge gateway")


class InferenceBroker:
    """Controller-owned per-run HTTPS CONNECT broker on a host-isolated internal network."""

    def __init__(self, image, upstream_key, docker, owner, env=None, budget=None):
        if not upstream_key:
            raise ValueError("inference broker requires an upstream inference key")
        if not docker or not owner:
            raise ValueError("inference broker requires resolved docker executable and run owner")
        self.image = image
        self.upstream_key = upstream_key
        self.env = base_docker_env(env)
        self.docker = docker
        self.owner = owner
        self.budget = budget
        self.network = f"crust-factory-net-{self.owner}"
        self.container = f"crust-factory-broker-{self.owner}"
        self.session_token = f"{SESSION_TOKEN_PREFIX}{secrets.token_hex(24)}"
        self.proxy_url = f"http://{BROKER_ALIAS}:{BROKER_PORT}"
        self.scratch = None
        self.ca_cert = None
        self.server_cert = None
        self.server_key = None
        self.state_dir = None
        self._network_attempted = False
        self._container_attempted = False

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
            "--env", "no_proxy=localhost,127.0.0.1",
            "--env", "ALL_PROXY=",
            "--env", "all_proxy=",
            "--env", "FTP_PROXY=",
            "--env", "ftp_proxy=",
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
        self._container_attempted = True
        self.ca_cert, self.server_cert, self.server_key = mint_pki(
            self.scratch / "pki", self.image, docker=self.docker,
            owner=self.owner, budget=self.budget, env=self.env,
        )
        self._network_attempted = True
        code, _ = run(
            [self.docker, "network", "create", "--internal",
             "-o", "com.docker.network.bridge.inhibit_ipv4=true",
             "--label", f"crust.factory.run={self.owner}", self.network],
            env=self.env, timeout=30, budget=self.budget,
        )
        if code:
            raise ValueError("failed to create per-run host-isolated internal broker network")

        _verify_isolated_network(self.docker, self.network, self.env, budget=self.budget)

        broker_env = {
            **self.env,
            "FACTORY_API_KEY": self.upstream_key,
            "BROKER_SESSION_TOKEN": self.session_token,
        }
        create_argv = [
            self.docker, "create", "--pull", "never",
            "--name", self.container,
            "--label", f"crust.factory.run={self.owner}",
            *container_sandbox_args(128, "256m", 1, "/tmp:rw,nosuid,nodev,size=64m,mode=1777"),
            "--env", "FACTORY_API_KEY",
            "--env", "BROKER_SESSION_TOKEN",
            "--env", f"BROKER_ALLOWLIST={','.join(ALLOWLIST)}",
            "--env", f"BROKER_BIND_HOST={BROKER_ALIAS}",
            "--env", f"BROKER_PORT={BROKER_PORT}",
            "--env", f"BROKER_CERT={BROKER_CERT_TARGET}",
            "--env", f"BROKER_KEY={BROKER_KEY_TARGET}",
            "--env", f"BROKER_READY_FILE={STATE_MOUNT_TARGET}/{READY_MARKER}",
            "--mount", f"type=bind,source={BROKER_SCRIPT.resolve()},target={BROKER_SCRIPT_TARGET},readonly",
            "--mount", f"type=bind,source={self.server_cert},target={BROKER_CERT_TARGET},readonly",
            "--mount", f"type=bind,source={self.server_key},target={BROKER_KEY_TARGET},readonly",
            "--mount", f"type=bind,source={self.state_dir},target={STATE_MOUNT_TARGET}",
            "--entrypoint", "python3", self.image, "-B", BROKER_SCRIPT_TARGET,
        ]
        code, _ = run(create_argv, env=broker_env, timeout=30, budget=self.budget)
        if code:
            raise ValueError("failed to create per-run inference broker container")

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

        ready = self.state_dir / READY_MARKER
        deadline = time.monotonic() + READY_TIMEOUT_SECONDS
        while not ready.exists():
            if time.monotonic() >= deadline:
                raise ValueError("per-run inference broker did not become ready in time")
            if self.budget is not None:
                self.budget.remaining(1.0)
            time.sleep(0.05)

    def close(self):
        from .quality import reconcile_owned_resources, remove_owned_containers
        errors = []
        if self._container_attempted:
            try:
                remove_owned_containers(self.docker, self.owner, env=self.env)
                self._container_attempted = False
            except (ValueError, OSError, subprocess.TimeoutExpired) as err:
                errors.append(str(err))
        if self._network_attempted:
            def remove_networks(net_ids):
                failed = False
                for net_id in net_ids:
                    rm_code, _ = run([self.docker, "network", "rm", net_id], env=self.env, timeout=30)
                    if rm_code:
                        failed = True
                return failed
            try:
                reconcile_owned_resources(
                    self.owner,
                    lambda label: run([self.docker, "network", "ls", "-q", "--filter", label],
                                      env=self.env, timeout=15),
                    remove_networks,
                    invalid_owner_error="invalid owned-network cleanup identity",
                    readback_error="per-run internal broker network inspection failed",
                    remove_error="per-run internal broker network cleanup failed",
                    remaining_error="per-run internal broker network remains after cleanup",
                )
                self._network_attempted = False
            except (OSError, ValueError, subprocess.TimeoutExpired) as err:
                errors.append(str(err))
        if self.scratch and self.scratch.exists():
            shutil.rmtree(self.scratch, ignore_errors=True)
        if errors:
            raise ValueError("; ".join(errors))


def _bind_host_listener():
    """Bound listening TCP socket on 0.0.0.0 to prove worker containers cannot reach host services."""
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", 0))
    srv.listen(5)
    return srv


def contains_any_secret(text, secrets_to_check):
    """True when text contains any non-empty secret value."""
    return any(secret and secret in text for secret in secrets_to_check)


def _sanitize_error_text(text, *secrets_to_scrub):
    if contains_any_secret(text, secrets_to_scrub):
        return "error text contained redacted probe credentials"
    return text


def verify_topology(image, docker, budget=None, env=None):
    """Verify broker key isolation, host-service isolation, internal network, and allowlist."""
    if not docker:
        raise ValueError("verify_topology requires resolved docker executable")
    upstream_sentinel = f"fk-probe-upstream-{secrets.token_hex(12)}"
    clean_env = base_docker_env(env)
    owner = uuid.uuid4().hex
    probe_name = f"crust-factory-broker-probe-{owner}"
    broker = InferenceBroker(
        image, upstream_sentinel, docker=docker, owner=owner, env=clean_env, budget=budget
    )
    listener = _bind_host_listener()
    host_port = listener.getsockname()[1]
    passed = False
    probe_error = None
    try:
        host_targets = ",".join(
            f"{ip}:{host_port}" for ip in _host_probe_ips(docker, clean_env, budget=budget)
        )
        broker.start()
        # Use a dedicated user-defined non-internal bridge so default-bridge icc=false does not block the control.
        egress_net = f"crust-factory-egress-net-{owner}"
        net_code, _ = run(
            [docker, "network", "create", "--label", f"crust.factory.run={owner}", egress_net],
            env=clean_env, timeout=15, budget=budget,
        )
        if net_code != 0:
            raise ValueError("controlled external-egress network creation failed")
        target_name = f"crust-factory-egress-target-{owner}"
        target_argv = [
            docker, "run", "-d", "--pull", "never",
            "--name", target_name,
            "--network", egress_net,
            "--label", f"crust.factory.run={owner}",
            *container_sandbox_args(32, "64m", 1, "/tmp:rw,nosuid,nodev,size=16m,mode=1777"),
            "--entrypoint", "python3", image, "-B", "-c", EGRESS_TARGET_SCRIPT,
        ]
        target_code, _ = run(target_argv, env=clean_env, timeout=30, budget=budget)
        if target_code != 0:
            raise ValueError("controlled external-egress target failed to start")
        inspect_code, target_ip_raw = run(
            [docker, "inspect", "-f", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", target_name],
            env=clean_env, timeout=15, budget=budget,
        )
        target_ip = target_ip_raw.strip()
        try:
            ipaddress.ip_address(target_ip)
        except ValueError:
            target_ip = ""
        if inspect_code != 0 or not target_ip:
            raise ValueError("controlled external-egress target address inspection failed")
        egress_env_args = ["--env", f"{EGRESS_TARGET_ENV}={target_ip}:{EGRESS_TARGET_PORT}"]

        def assert_egress_control(phase):
            control_argv = [
                docker, "run", "--rm", "--pull", "never",
                "--name", f"crust-factory-egress-control-{phase}-{owner}",
                "--network", egress_net,
                "--label", f"crust.factory.run={owner}",
                *container_sandbox_args(64, "128m", 1, "/tmp:rw,nosuid,nodev,size=32m,mode=1777"),
                *egress_env_args,
                "--entrypoint", "python3", image, "-B", "-c", EGRESS_CONTROL_SCRIPT,
            ]
            ctrl_code, ctrl_output = run(control_argv, env=clean_env, timeout=30, budget=budget)
            if ctrl_code != 0 or "egress-control: ok" not in ctrl_output.splitlines():
                raise ValueError(
                    f"controlled external-egress reachability control ({phase}) failed outside worker network"
                )

        assert_egress_control("pre")
        probe_env = {**clean_env, **broker.worker_env_overlay()}
        argv = [
            docker, "run", "--rm", "--pull", "never",
            "--name", probe_name,
            *container_sandbox_args(128, "256m", 1, "/tmp:rw,nosuid,nodev,size=64m,mode=1777"),
            "--env", f"PROBE_ALLOW_HOST={ALLOWLIST[0]}",
            *egress_env_args,
            "--env", f"PROBE_HOST_TARGETS={host_targets}",
            "--env", f"PROBE_TOKEN_PREFIX={SESSION_TOKEN_PREFIX}",
            "--env", f"PROBE_BROKER_KEY_PATH={BROKER_KEY_TARGET}",
            *broker.worker_args(),
            "--entrypoint", "python3", image, "-B", "-c", PROBE_SCRIPT,
        ]
        code, output = run(argv, env=probe_env, timeout=45, budget=budget)
        if upstream_sentinel in output:
            raise ValueError("probe output contained synthetic upstream sentinel")
        if code != 0 or "broker-isolation: ok" not in output.splitlines():
            raise ValueError("worker inference isolation topology probe failed")
        # Confirm target stayed alive and accepting connections throughout the negative worker check.
        assert_egress_control("post")
        passed = True
    except (ValueError, OSError, subprocess.TimeoutExpired) as err:
        probe_error = err
    finally:
        try:
            listener.close()
        except OSError:
            pass
        cleanup_error = None
        try:
            broker.close()
        except ValueError as err:
            cleanup_error = _sanitize_error_text(str(err), upstream_sentinel, broker.session_token)
        if probe_error is not None:
            if cleanup_error:
                probe_text = _sanitize_error_text(str(probe_error), upstream_sentinel, broker.session_token)
                raise ValueError(f"{probe_text}; cleanup failed: {cleanup_error}") from None
            raise probe_error
        if passed and cleanup_error:
            raise ValueError(cleanup_error)
