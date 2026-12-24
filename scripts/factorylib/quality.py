"""Exact-commit quality records, kept outside every candidate-writable path."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import re
import uuid

from .contract import fields, read_contract
from .evidence import IDENTITY, RESULT_BYTES, identity, load_result, validate_result
from .process import Budget, run
from .worker import ROOT, execute_worker


MARKER = "gate: PASSED, every step ran"
SECRETS = ("GH_TOKEN", "GITHUB_TOKEN", "FACTORY_API_KEY", "PIPELINE_GH_TOKEN")


class RevisionNeeded(ValueError):
    """Valid but non-approving scorer output can enter the bounded revision loop."""

    def __init__(self, message, findings=()):
        super().__init__(message)
        self.findings = list(findings)


FACTORY_VOLUME_PREFIX = "crust-factory"
FACTORY_VOLUME_KINDS = ("cargo", "target")
OWNER_HEX_PATTERN = r"[0-9a-f]{32}"
FACTORY_VOLUME_PATTERN = re.compile(
    rf"{re.escape(FACTORY_VOLUME_PREFIX)}-(?:{'|'.join(FACTORY_VOLUME_KINDS)})-({OWNER_HEX_PATTERN})"
)
LOCAL_DOCKER_STRIP_ENV = (
    "DOCKER_HOST",
    "DOCKER_TLS_VERIFY",
    "DOCKER_CERT_PATH",
    "COMPOSE_FILE",
    "COMPOSE_PROFILES",
    "COMPOSE_PROJECT_NAME",
)


def local_docker_cmd(docker, *args):
    """Build a Docker CLI invocation pinned to the local default context."""
    return [docker, "--context", "default", *args]


def local_docker_env(env=None):
    """Strip variables that redirect Docker or Compose away from the local default daemon."""
    source = os.environ if env is None else env
    return {key: value for key, value in source.items() if key not in LOCAL_DOCKER_STRIP_ENV}


def _uses_non_local_docker_endpoint(env):
    """Return True when env selects a Docker endpoint or TLS setting outside local default."""
    source = os.environ if env is None else env
    if any(source.get(key) for key in ("DOCKER_HOST", "DOCKER_TLS_VERIFY", "DOCKER_CERT_PATH")):
        return True
    context = source.get("DOCKER_CONTEXT")
    return bool(context and context != "default")


def volume_names(owner):
    return [f"{FACTORY_VOLUME_PREFIX}-{kind}-{owner}" for kind in FACTORY_VOLUME_KINDS]


def validate_volume_selection(owners=None, volumes=None):
    owner_set = set()
    for owner in owners or ():
        if not isinstance(owner, str) or not re.fullmatch(OWNER_HEX_PATTERN, owner):
            raise ValueError(f"invalid factory volume owner: {owner!r}")
        owner_set.add(owner)
    volume_set = set()
    for name in volumes or ():
        if not isinstance(name, str) or not FACTORY_VOLUME_PATTERN.fullmatch(name):
            raise ValueError(f"invalid factory cache volume name: {name!r}")
        volume_set.add(name)
    return owner_set, volume_set


def _discover_orphaned_volumes(docker, budget=None, env=None, owners=None, volumes=None):
    """Return (sorted local orphan names, set of non-local/Swarm volume names)."""
    owner_set, volume_set = validate_volume_selection(owners=owners, volumes=volumes)
    clean_env = local_docker_env(env)
    code, output = run(
        local_docker_cmd(docker, "volume", "ls", "--format", "{{json .}}"),
        timeout=30, budget=budget, env=clean_env,
    )
    if code:
        raise ValueError("factory cache volume listing failed")
    candidates = set()
    swarm_names = set()
    for line in output.splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            record = json.loads(line)
        except ValueError:
            raise ValueError("factory cache volume listing is malformed") from None
        if not isinstance(record, dict) or not isinstance(record.get("Name"), str):
            raise ValueError("factory cache volume listing is malformed")
        name = record["Name"]
        # Exclude Swarm cluster volumes: local `docker ps` cannot see remote-node mounts,
        # and `docker volume rm` cannot restrict deletion to local scope if names collide.
        if record.get("Scope") != "local" or record.get("Availability") not in (None, "", "N/A"):
            swarm_names.add(name)
            continue
        match = FACTORY_VOLUME_PATTERN.fullmatch(name)
        if not match or name in candidates:
            continue
        owner = match.group(1)
        if (owner_set and owner not in owner_set) or (volume_set and name not in volume_set):
            continue
        candidates.add(name)
    orphans = []
    for name in sorted(candidates):
        code, users = run(local_docker_cmd(docker, "ps", "--all", "--quiet", "--filter", f"volume={name}"),
                          timeout=30, budget=budget, env=clean_env)
        if code:
            raise ValueError(f"cannot verify usage of factory cache volume {name}")
        if not users.split():
            orphans.append(name)
    return orphans, swarm_names


def orphaned_factory_volumes(docker, budget=None, env=None, owners=None, volumes=None):
    """Sorted list of local per-run factory cache volumes no existing container references."""
    orphans, _ = _discover_orphaned_volumes(docker, budget=budget, env=env, owners=owners, volumes=volumes)
    return orphans


def remove_orphaned_volumes(docker, env=None, owners=None, volumes=None):
    """Remove selected unused local per-run factory cache volumes; return (removed, failed)."""
    clean_env = local_docker_env(env)
    orphans, swarm_names = _discover_orphaned_volumes(docker, env=clean_env, owners=owners, volumes=volumes)
    removed = []
    failed = []
    for name in orphans:
        if name in swarm_names:
            # Fail closed: `docker volume rm` has no --scope local flag and can fall
            # through to deleting a same-named unused Swarm cluster volume under races.
            failed.append(name)
            continue
        # Omit --force so Docker keeps in-use protection.
        code, _ = run(local_docker_cmd(docker, "volume", "rm", name), timeout=60, env=clean_env)
        if code == 0:
            removed.append(name)
        else:
            failed.append(name)
    return removed, failed


def release_abandoned_fetch_leases(docker, owners, env=None):
    """Remove exited fetch-lease containers for explicitly selected owners; return (released, failed)."""
    owner_set, _ = validate_volume_selection(owners=owners)
    if not owner_set:
        raise ValueError("abandoned fetch-lease recovery requires at least one --owner")
    clean_env = local_docker_env(env)
    released = []
    failed = []
    for owner in sorted(owner_set):
        lease_pattern = re.compile(rf"crust-fetch-lease-{owner}-[0-9]+")
        seen_ids = set()
        for status in ("exited", "dead"):
            code, output = run(
                local_docker_cmd(
                    docker, "ps", "--all", "--no-trunc",
                    "--filter", f"label=crust.factory.run={owner}",
                    "--filter", f"status={status}",
                    "--format", "{{.ID}}\t{{.Names}}",
                ),
                timeout=30, env=clean_env,
            )
            if code:
                raise ValueError(f"cannot inspect abandoned fetch leases for owner {owner}")
            for line in output.splitlines():
                line = line.strip()
                if not line:
                    continue
                parts = line.split("\t", 1)
                if len(parts) != 2:
                    raise ValueError("abandoned fetch-lease listing is malformed")
                cid, cname = parts[0].strip(), parts[1].strip()
                if not lease_pattern.fullmatch(cname):
                    continue
                # Require untruncated 64-char IDs so Docker cannot match a short ID against an unrelated name.
                if not re.fullmatch(r"[0-9a-f]{64}", cid):
                    raise ValueError(f"abandoned fetch-lease listing returned truncated container ID for {cname}")
                if cid in seen_ids:
                    continue
                seen_ids.add(cid)
                # Omit --force so Docker never kills a running container.
                rm_code, _ = run(local_docker_cmd(docker, "rm", cid), timeout=30, env=clean_env)
                if rm_code == 0:
                    released.append(cname)
                else:
                    failed.append(cname)
    return released, failed


def reconcile_owned_resources(owner, list_resources, remove_resources, *,
                              invalid_owner_error, readback_error,
                              remove_error, remaining_error):
    if not re.fullmatch(OWNER_HEX_PATTERN, owner):
        raise ValueError(invalid_owner_error)
    label = f"label=crust.factory.run={owner}"
    code, output = list_resources(label)
    ids = output.split()
    if code or len(ids) > 100 or any(not re.fullmatch(r"[a-f0-9]{12,64}", value) for value in ids):
        raise ValueError(readback_error)
    if not ids:
        return
    if remove_resources(ids):
        raise ValueError(remove_error)
    code, output = list_resources(label)
    if code or output.strip():
        raise ValueError(remaining_error)


def remove_owned_containers(docker, owner, env=None, *, local=True):
    cmd = local_docker_cmd if local else (lambda exe, *args: [exe, *args])
    clean_env = local_docker_env(env) if local else env
    reconcile_owned_resources(
        owner,
        lambda label: run(cmd(docker, "ps", "--all", "--quiet", "--filter", label), env=clean_env, timeout=15),
        lambda ids: run(cmd(docker, "rm", "--force", *ids), env=clean_env, timeout=15)[0] != 0,
        invalid_owner_error="invalid owned-container cleanup identity",
        readback_error="owned build-container cleanup readback failed",
        remove_error="owned build-container cleanup failed",
        remaining_error="owned build containers remain after cleanup",
    )


def remove_owned_build(docker, owner, env=None):
    clean_env = local_docker_env(env)
    local_error = None
    try:
        remove_owned_containers(docker, owner, env=clean_env, local=True)
        code, _ = run(local_docker_cmd(docker, "volume", "rm", "--force", *volume_names(owner)),
                      env=clean_env, timeout=60)
        if code:
            raise ValueError("per-run build volume cleanup failed")
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        local_error = error
    remote_error = None
    if _uses_non_local_docker_endpoint(env):
        # Controller-owned fallback validators (scripts/openspec) run on the inherited
        # endpoint; reconcile owned containers there too without touching remote volumes.
        try:
            remove_owned_containers(docker, owner, env=env, local=False)
        except (OSError, ValueError, subprocess.TimeoutExpired) as error:
            remote_error = error
    if local_error and remote_error:
        raise ValueError(
            f"{local_error}; inherited-endpoint container cleanup also failed: {remote_error}"
        ) from local_error
    if local_error:
        raise local_error
    if remote_error:
        raise remote_error


def evidence_root():
    configured = os.environ.get("FACTORY_EVIDENCE_DIR")
    if configured:
        return Path(configured)
    state = os.environ.get("XDG_STATE_HOME") or str(Path.home() / ".local/state")
    return Path(state) / "crust-factory/evidence"


def contains_raw(value, body):
    """Search parsed strings, so JSON escaping cannot hide a copied issue body."""
    if isinstance(value, str):
        return body in value
    if isinstance(value, dict):
        return any(contains_raw(key, body) or contains_raw(item, body) for key, item in value.items())
    if isinstance(value, list):
        return any(contains_raw(item, body) for item in value)
    return False


class Quality:
    def __init__(self, tree, repository, issue, slug, work_item, budget=None, policy=None, owner=None,
                 contract_root=None):
        self.tree = Path(tree).resolve()
        self.contract_root = Path(contract_root or ROOT).resolve()
        self.repository = repository
        self.issue = issue
        self.slug = slug
        self.work_item = work_item
        self.policy = policy or read_contract(self.contract_root)["policy"]
        self.budget = budget or Budget(self.policy["total_seconds"])
        self.owner = owner or os.environ.get("RDC_OWNER", "")
        if (type(issue) is not int or issue < 1
                or not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repository)
                or not re.fullmatch(r"[a-z0-9][a-z0-9-]*", slug)):
            raise ValueError("invalid quality execution identity")
        # Gate code can write anywhere under the tree and its reports mount, so
        # authoritative records live in controller state keyed by tree location.
        self.root = evidence_root().resolve()
        tree_key = hashlib.sha256(str(self.tree).encode()).hexdigest()[:16]
        self.directory = self.root / f"{repository.replace('/', '-')}-{issue}-{tree_key}"
        if self.directory.is_relative_to(self.tree):
            raise ValueError("quality evidence must live outside the candidate tree")
        self.git_binary = os.environ.get("FACTORY_GIT_BIN", "git")

    def git(self, *args):
        env = {key: value for key, value in os.environ.items() if key not in SECRETS}
        code, output = run([self.git_binary, *args], cwd=self.tree, env=env, timeout=30, budget=self.budget)
        if code:
            raise ValueError("quality cannot verify the current Git commit")
        return output.strip()

    def expected(self):
        return {"version": 1, "repository": self.repository, "issue": self.issue,
                "slug": self.slug, "head": self.git("rev-parse", "HEAD"), "stage": "score"}

    def unchanged(self, expected):
        if self.git("rev-parse", "HEAD") != expected["head"] or self.git("status", "--porcelain"):
            raise ValueError("commit changed during quality verification; all quality evidence is stale")

    def path(self, name):
        if self.directory.is_symlink() or self.directory.parent.is_symlink():
            raise ValueError("quality report directory must not be a symlink")
        path = self.directory / f"{name}.json"
        if path.is_symlink():
            raise ValueError("quality report must not be a symlink")
        return path

    def write(self, name, value):
        path = self.path(name)
        path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
        encoded = (json.dumps(value, allow_nan=False) + "\n").encode("utf-8")
        if len(encoded) > RESULT_BYTES:
            raise ValueError("persisted quality result exceeds 64 KiB")
        descriptor, temporary = tempfile.mkstemp(dir=path.parent)
        with os.fdopen(descriptor, "wb") as stream:
            stream.write(encoded)
        os.replace(temporary, path)

    def verify_gate(self, expected=None):
        expected = expected or self.expected()
        value = load_result(self.path("gate"))
        fields(value, IDENTITY | {"marker", "exit_code"})
        identity(value, expected)
        if value["marker"] != MARKER or type(value["exit_code"]) is not int or value["exit_code"] != 0:
            raise ValueError("full-gate completion evidence is missing")
        self.unchanged(expected)
        return value

    def snapshot(self, head, destination, index):
        """Materialize exactly the committed tree, without ignored or untracked build inputs."""
        destination.mkdir()
        env = {key: value for key, value in os.environ.items() if key not in SECRETS}
        env["GIT_INDEX_FILE"] = str(index)
        # A path checkout ignores export-ignore attributes, which a candidate could use to hide files.
        code, _ = run([self.git_binary, "-c", "core.hooksPath=/dev/null", "-c", "core.autocrlf=false",
                       "--work-tree", str(destination), "checkout", head, "--", "."],
                      cwd=self.tree, env=env, timeout=120, budget=self.budget)
        if code:
            raise ValueError("quality cannot materialize the committed gate snapshot")

    def verify_gate_control(self, tree):
        for relative in ("justfile", "scripts/gate"):
            candidate = tree / relative
            trusted = ROOT / relative
            if (candidate.is_symlink() or not candidate.is_file() or not trusted.is_file()
                    or candidate.read_bytes() != trusted.read_bytes()):
                raise ValueError(f"candidate full-gate control differs from trusted {relative}")

    def gate(self, reuse=False):
        path = self.path("gate")
        if reuse and path.exists():
            return self.verify_gate()
        if path.exists():
            path.unlink()
        if os.environ.get("RUST_DEVCONTAINER") == "1":
            raise ValueError("factory gate requires its credential-free container; "
                             "RUST_DEVCONTAINER=1 would run candidate code unsandboxed")
        expected = self.expected()
        if self.git("status", "--porcelain"):
            raise ValueError("full gate requires a clean committed checkout")
        env = {key: value for key, value in os.environ.items() if key not in SECRETS}
        # Authoritative gates run the pinned image at no less than the repository floor.
        env.pop("RDC_IMAGE", None)
        configured = env.get("GATE_COVERAGE_MIN", "")
        env["GATE_COVERAGE_MIN"] = (configured if re.fullmatch(r"[0-9]{1,3}(\.[0-9]+)?", configured)
                                    and 90 <= float(configured) <= 100 else "90")
        env["GATE_SNAPSHOT"] = "1"
        run_id = self.owner or uuid.uuid4().hex
        env["RDC_OWNER"] = run_id
        # Candidate files must not supply Compose variables such as the image or coverage floor.
        env["COMPOSE_DISABLE_ENV_FILE"] = "1"
        # Writable caches are per run: a candidate's build cannot alter later gates.
        volumes = volume_names(run_id)
        env["RDC_CARGO_HOME_VOLUME"], env["RDC_GATE_TARGET_VOLUME"] = volumes
        scratch = Path(tempfile.mkdtemp(prefix="crust-factory-gate-",
                                        dir=os.environ.get("FACTORY_SCRATCH_DIR")))
        snapshot = scratch / "tree"
        reports = scratch / "reports"
        env["RDC_REPORTS"] = str(reports)
        gate_failure = None
        cleanup_failure = None
        docker = env.get("FACTORY_DOCKER_BIN", "docker")
        try:
            try:
                self.snapshot(expected["head"], snapshot, scratch / "index")
                command = os.environ.get("FACTORY_GATE_CMD")
                if command:
                    argv = ["bash", "-c", command]
                else:
                    self.verify_gate_control(snapshot)
                    argv = [str(ROOT / "scripts/in-container"), "--tree", str(snapshot), "just", "gate"]
                code, output = run(argv, cwd=snapshot, env=env,
                                   timeout=self.policy["total_seconds"], budget=self.budget)
                if code != 0 or MARKER not in output.splitlines():
                    gate_failure = ValueError("full gate failed, was incomplete, or omitted its completion marker")
            except BaseException as error:
                gate_failure = error
        finally:
            try:
                remove_owned_build(docker, run_id, env=env)
            except (OSError, ValueError, subprocess.TimeoutExpired) as error:
                cleanup_failure = error
            finally:
                shutil.rmtree(scratch, ignore_errors=True)
        if gate_failure:
            if cleanup_failure and not isinstance(gate_failure, Exception):
                gate_failure.add_note(f"gate cleanup also failed: {cleanup_failure}")
                raise gate_failure
            if cleanup_failure:
                raise ValueError(f"{gate_failure}; gate cleanup also failed: {cleanup_failure}") from gate_failure
            raise gate_failure
        if cleanup_failure:
            raise cleanup_failure
        self.unchanged(expected)
        value = {**expected, "marker": MARKER, "exit_code": 0}
        self.write("gate", value)
        return value

    def score(self, issue):
        expected = self.expected()
        gate = self.verify_gate(expected)
        scorers = read_contract(self.contract_root)["scorers"]
        for name in scorers:
            path = self.path(name)
            if path.exists():
                path.unlink()
        values = []
        body = issue.get("body", "")
        for name in scorers:
            output = execute_worker(self.tree, expected, issue, self.work_item,
                                    scorer=name, budget=self.budget, gate=gate,
                                    contract_root=self.contract_root)
            value = output.result
            validate_result("scorer", value, {**expected, "scorer": name})
            if len(body) >= 24 and contains_raw(value, body):
                raise ValueError("scorer result contains the raw issue payload")
            self.unchanged(expected)
            self.write(name, value)
            values.append(value)
        findings = []
        rejected = []
        for name, value in zip(scorers, values):
            try:
                validate_result("scorer", value, {**expected, "scorer": name}, require_approve=True)
            except ValueError as error:
                rejected.append(name)
                findings.extend(f"{name}: {finding}" for finding in value["findings"])
                if not value["findings"]:
                    findings.append(f"{name}: {error}")
        if rejected:
            raise RevisionNeeded(f"{', '.join(rejected)} requires revision; current-head approval is missing",
                                 findings)
        self.unchanged(expected)
        return {"head": expected["head"], "stage": "score"}

    def handoff(self):
        expected = self.expected()
        self.verify_gate(expected)
        for name in read_contract(self.contract_root)["scorers"]:
            validate_result("scorer", load_result(self.path(name)),
                            {**expected, "scorer": name}, require_approve=True)
        self.unchanged(expected)
        return {"head": expected["head"], "stage": "handoff"}
