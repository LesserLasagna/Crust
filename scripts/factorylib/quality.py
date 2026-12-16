"""Exact-commit quality records, kept outside every candidate-writable path."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import tempfile
import re
import uuid

from .contract import fields, read_contract
from .evidence import IDENTITY, identity, load_result, validate_result
from .process import Budget, run
from .worker import ROOT, execute_worker


MARKER = "gate: PASSED, every step ran"
SCORERS = ("code-quality", "spec-conformance")
SECRETS = ("GH_TOKEN", "GITHUB_TOKEN", "FACTORY_API_KEY", "PIPELINE_GH_TOKEN")


class RevisionNeeded(ValueError):
    """Valid but non-approving scorer output can enter the bounded revision loop."""

    def __init__(self, message, findings=()):
        super().__init__(message)
        self.findings = list(findings)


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
        descriptor, temporary = tempfile.mkstemp(dir=path.parent)
        with os.fdopen(descriptor, "w") as stream:
            json.dump(value, stream, allow_nan=False)
            stream.write("\n")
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
        run_id = self.owner or uuid.uuid4().hex
        if self.owner:
            env["RDC_OWNER"] = self.owner
        # Candidate files must not supply Compose variables such as the image or coverage floor.
        env["COMPOSE_DISABLE_ENV_FILE"] = "1"
        # Writable caches are per run: a candidate's build cannot alter later gates.
        volumes = [f"crust-factory-cargo-{run_id}", f"crust-factory-target-{run_id}"]
        env["RDC_CARGO_HOME_VOLUME"], env["RDC_GATE_TARGET_VOLUME"] = volumes
        reports = Path(tempfile.mkdtemp(prefix="crust-factory-gate-reports-",
                                        dir=os.environ.get("FACTORY_SCRATCH_DIR")))
        env["RDC_REPORTS"] = str(reports)
        command = os.environ.get("FACTORY_GATE_CMD")
        # The default launcher and Compose file come from the controller, never the candidate.
        argv = ["bash", "-c", command] if command else [
            str(ROOT / "scripts/in-container"), "--tree", str(self.tree), "just", "gate"]
        try:
            code, output = run(argv, cwd=self.tree, env=env,
                               timeout=self.policy["total_seconds"], budget=self.budget)
        finally:
            shutil.rmtree(reports, ignore_errors=True)
            cleanup, _ = run([os.environ.get("FACTORY_DOCKER_BIN", "docker"), "volume", "rm",
                              "--force", *volumes], env=env, timeout=60)
            if cleanup:
                raise ValueError("per-run gate volume cleanup failed; remove only this run's volumes")
        if code != 0 or MARKER not in output.splitlines():
            raise ValueError("full gate failed, was incomplete, or omitted its completion marker")
        self.unchanged(expected)
        value = {**expected, "marker": MARKER, "exit_code": 0}
        self.write("gate", value)
        return value

    def score(self, issue):
        expected = self.expected()
        gate = self.verify_gate(expected)
        for name in SCORERS:
            path = self.path(name)
            if path.exists():
                path.unlink()
        values = []
        body = issue.get("body", "")
        for name in SCORERS:
            output = execute_worker(self.tree, expected, issue, self.work_item,
                                    scorer=name, budget=self.budget,
                                    worker_seconds=self.policy["worker_seconds"], gate=gate,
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
        for name, value in zip(SCORERS, values):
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
        for name in SCORERS:
            validate_result("scorer", load_result(self.path(name)),
                            {**expected, "scorer": name}, require_approve=True)
        self.unchanged(expected)
        return {"head": expected["head"], "stage": "handoff"}
