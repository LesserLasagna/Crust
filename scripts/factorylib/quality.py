"""Exact-commit quality records, inaccessible to disposable worker checkouts."""

import json
import os
from pathlib import Path
import tempfile
import re

from .contract import fields, read_contract
from .evidence import IDENTITY, identity, load_result, validate_result
from .process import Budget, run
from .worker import ROOT, execute_worker


MARKER = "gate: PASSED, every step ran"
SCORERS = ("code-quality", "spec-conformance")


class RevisionNeeded(ValueError):
    """Valid but non-approving scorer output can enter the bounded revision loop."""

    def __init__(self, message, findings=()):
        super().__init__(message)
        self.findings = list(findings)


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
        self.directory = self.tree / f".reports/factory/evidence/{repository.replace('/', '-')}-{issue}"
        self.git_binary = os.environ.get("FACTORY_GIT_BIN", "git")
        if (type(issue) is not int or issue < 1
                or not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repository)
                or not re.fullmatch(r"[a-z0-9][a-z0-9-]*", slug)):
            raise ValueError("invalid quality execution identity")

    def git(self, *args):
        code, output = run([self.git_binary, *args], cwd=self.tree, timeout=30, budget=self.budget)
        if code:
            raise ValueError("quality cannot verify the current Git commit")
        return output.strip()

    def expected(self):
        return {"version": 1, "repository": self.repository, "issue": self.issue,
                "slug": self.slug, "head": self.git("rev-parse", "HEAD"), "stage": "score"}

    def path(self, name):
        parent = self.tree
        for part in self.directory.relative_to(self.tree).parts:
            parent = parent / part
            if parent.is_symlink():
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

    def verify_gate(self):
        value = load_result(self.path("gate"))
        fields(value, IDENTITY | {"marker", "exit_code"})
        identity(value, self.expected())
        if value["marker"] != MARKER or type(value["exit_code"]) is not int or value["exit_code"] != 0:
            raise ValueError("full-gate completion evidence is missing")
        if self.git("status", "--porcelain"):
            raise ValueError("quality evidence does not cover uncommitted changes")
        return value

    def gate(self, reuse=False):
        path = self.path("gate")
        if reuse and path.exists():
            return self.verify_gate()
        if path.exists():
            path.unlink()
        expected = self.expected()
        if self.git("status", "--porcelain"):
            raise ValueError("full gate requires a clean committed checkout")
        env = {key: value for key, value in os.environ.items()
               if key not in ("GH_TOKEN", "GITHUB_TOKEN", "FACTORY_API_KEY", "PIPELINE_GH_TOKEN")}
        if self.owner:
            env["RDC_OWNER"] = self.owner
        # Candidate files must not supply Compose variables such as the image or coverage floor.
        env["COMPOSE_DISABLE_ENV_FILE"] = "1"
        command = os.environ.get("FACTORY_GATE_CMD", "scripts/in-container --no-fetch just gate")
        code, output = run(["bash", "-c", command], cwd=self.tree, env=env,
                           timeout=self.policy["total_seconds"], budget=self.budget)
        if code != 0 or MARKER not in output.splitlines():
            raise ValueError("full gate failed, was incomplete, or omitted its completion marker")
        if self.git("rev-parse", "HEAD") != expected["head"] or self.git("status", "--porcelain"):
            raise ValueError("commit changed during gate; all quality evidence is stale")
        value = {**expected, "marker": MARKER, "exit_code": 0}
        self.write("gate", value)
        return value

    def score(self, issue):
        gate = self.verify_gate()
        for name in SCORERS:
            path = self.path(name)
            if path.exists():
                path.unlink()
        expected = self.expected()
        values = []
        for name in SCORERS:
            output = execute_worker(self.tree, expected, issue, self.work_item,
                                    scorer=name, budget=self.budget,
                                    worker_seconds=self.policy["worker_seconds"], gate=gate,
                                    contract_root=self.contract_root)
            value = output.result
            validate_result("scorer", value, {**expected, "scorer": name})
            body = issue.get("body", "")
            if len(body) >= 24 and body in json.dumps(value):
                raise ValueError("scorer result contains the raw issue payload")
            if self.expected()["head"] != expected["head"]:
                raise ValueError("commit changed during scoring; all scorer evidence is stale")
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
        return {"head": expected["head"], "stage": "score"}

    def handoff(self):
        self.verify_gate()
        expected = self.expected()
        for name in SCORERS:
            validate_result("scorer", load_result(self.path(name)),
                            {**expected, "scorer": name}, require_approve=True)
        return {"head": expected["head"], "stage": "handoff"}
