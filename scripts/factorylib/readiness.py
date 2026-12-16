"""Non-mutating factory readiness checks with explicit evidence states."""

import json
import os
import re
import shlex
import shutil
import subprocess
import uuid

from .contract import read_contract
from .process import run
from .forge import completed_review, Forge


class Report:
    def __init__(self, mode):
        self.mode = mode
        self.checks = []

    def add(self, name, state, evidence, remediation="", required=True):
        self.checks.append({"id": name, "state": state, "required": required,
                            "evidence": evidence, "remediation": remediation})

    def result(self):
        ready = all(c["state"] == "passed" for c in self.checks if c["required"])
        return {"version": 1, "mode": self.mode, "ready": ready, "checks": self.checks}


def offline(tree, report, budget=None, env=None):
    for name in ("python3", "git", "gh", "docker", "jq", "droid"):
        executable = os.environ.get(f"FACTORY_{name.upper()}_BIN", name)
        present = shutil.which(executable) is not None
        report.add(f"command-{name}", "passed" if present else "blocked",
                   "command available" if present else "command missing",
                   "" if present else "Use the configured runner; do not install an environment repair.")
    configured = os.environ.get("FACTORY_OPENSPEC_BIN")
    if configured:
        # Execution uses an explicit override as given, so readiness must not fall back.
        present = shutil.which(configured) is not None
        report.add("command-openspec", "passed" if present else "blocked",
                   "Configured OpenSpec command available." if present
                   else "Configured FACTORY_OPENSPEC_BIN does not resolve to an executable.",
                   "" if present else "Fix or unset FACTORY_OPENSPEC_BIN; do not install a repair.")
    elif shutil.which("openspec") and (tree / "scripts/openspec").is_file():
        report.add("command-openspec", "passed", "scripts/openspec resolves an installed OpenSpec command.")
    else:
        try:
            code, _ = run([os.environ.get("FACTORY_DOCKER_BIN", "docker"), "image", "inspect",
                           os.environ.get("OPENSPEC_IMAGE", "pictcaster-openspec:3645c5561a27")],
                          timeout=30, budget=budget, env=env)
            present = code == 0 and (tree / "scripts/openspec").is_file()
        except (OSError, ValueError, subprocess.TimeoutExpired):
            present = False
        report.add("command-openspec", "passed" if present else "blocked",
                   "Existing OpenSpec image available." if present else "OpenSpec command/image unavailable.",
                   "" if present else "Use a runner with OpenSpec already provisioned; do not install a repair.")
    contract = None
    try:
        contract = read_contract(tree)
        report.add("manifest", "passed",
                   "Supported literal contract, references, board mapping, runtime budgets, and pins agree.")
    except (ValueError, OSError, KeyError, TypeError, IndexError):
        report.add("manifest", "blocked",
                   "Manifest references, supported syntax, runtime policy, or pins failed validation.",
                   "Run python3 scripts/factory-contract <repository-path> for the exact local failure.")
    droid_in_image(report, contract, budget, env)
    command = os.environ.get("FACTORY_PREFLIGHT_CMD")
    argv = shlex.split(command) if command else [str(tree / "scripts/in-container"),
                                                "--no-fetch", "just", "preflight"]
    try:
        code, output = run(argv, cwd=tree, timeout=90, budget=budget, env=env)
        passed = code == 0 and "preflight: ready" in output.splitlines()
        report.add("preflight", "passed" if passed else "blocked",
                   "Pinned environment preflight passed." if passed else "Preflight did not complete successfully.",
                   "" if passed else "Run scripts/in-container just preflight; report missing tools without installing them.")
    except (OSError, ValueError, subprocess.TimeoutExpired):
        report.add("preflight", "not-run", "Preflight could not finish.",
                   "Check runner availability and the bounded preflight command.")
    inference_isolation(report)
    return contract


def inference_isolation(report):
    """Tool-capable workers hold the reusable upstream key until inference is brokered."""
    report.add("worker-inference-isolation", "blocked",
               "Workers would receive the reusable FACTORY_API_KEY alongside shell tools and open "
               "egress; no brokered inference proxy exists.",
               "Provide brokered inference with restricted worker egress before autonomous execution.")


def sandbox(image, droid, *extra, name=None):
    argv = [os.environ.get("FACTORY_DOCKER_BIN", "docker"), "run", "--rm", "--pull", "never"]
    if name:
        argv += ["--name", name]
    return argv + [
        "--read-only", "--cap-drop", "ALL", "--security-opt", "no-new-privileges:true",
        "--pids-limit", "256", "--memory", "1g", "--cpus", "1",
        "--user", f"{os.getuid()}:{os.getgid()}",
        "--tmpfs", "/tmp:rw,exec,nosuid,nodev,size=256m,mode=1777",
        *extra,
        "--mount", f"type=bind,source={os.path.realpath(droid)},target=/opt/droid,readonly"]


def droid_in_image(report, contract, budget, env):
    """Execute the configured binary in the worker image without a model request."""
    droid = shutil.which(os.environ.get("FACTORY_DROID_BIN", "droid"))
    if not contract or not droid:
        report.add("droid-in-image", "not-run", "Pinned image or Droid binary unavailable.",
                   "Resolve the manifest and command blockers first.")
        return
    argv = sandbox(contract["image"], droid, "--network", "none", "--env", "HOME=/tmp") + [
        "--entrypoint", "/opt/droid", contract["image"], "--version"]
    try:
        code, _ = run(argv, timeout=60, budget=budget, env=env)
        passed = code == 0
    except (OSError, ValueError, subprocess.TimeoutExpired):
        passed = False
    report.add("droid-in-image", "passed" if passed else "blocked",
               "Configured Droid binary executes in the pinned worker image." if passed
               else "Configured Droid binary cannot execute in the pinned worker image.",
               "" if passed else "Use a Droid build compatible with the pinned image; do not install a repair.")


def online(tree, report, contract):
    forge = Forge(contract["repository"])

    def check(name, operation, remediation):
        try:
            evidence = operation()
            report.add(name, "passed", evidence)
        except (ValueError, OSError, KeyError, TypeError, subprocess.TimeoutExpired):
            report.add(name, "blocked", "Required remote evidence is unavailable or does not satisfy policy.",
                       remediation)

    def identity():
        user = forge.read("api", "user")
        if not user.get("login") or user["login"] == "github-actions[bot]":
            raise ValueError("effective user identity unavailable")
        return "Effective forge user identity verified."

    def repository():
        value, scopes = forge.capabilities()
        if value.get("permissions", {}).get("push") is not True or "repo" not in scopes:
            raise ValueError("repository/PR write and event capability unverified")
        return "Repository write and PR/event capability verified from user token repo scope."

    def project():
        owner = contract["repository"].split("/")[0]
        project = forge.read("project", "view", str(contract["project"]), "--owner", owner, "--format", "json")
        query = "query($id:ID!){node(id:$id){... on ProjectV2{id viewerCanUpdate}}}"
        value = forge.read("api", "graphql", "-f", f"query={query}", "-f", f"id={project['id']}")
        if value["data"]["node"]["viewerCanUpdate"] is not True:
            raise ValueError("required board cannot be updated")
        return "Required project read and viewer update permission verified without mutation."

    def protection():
        value, _ = forge.capabilities()
        if value.get("allow_squash_merge") is not True:
            raise ValueError("protected squash unavailable")
        rules = forge.api("rules/branches/main")
        pull = [r["parameters"] for r in rules if r["type"] == "pull_request"]
        checks = [r["parameters"] for r in rules if r["type"] == "required_status_checks"]
        if not pull or not checks:
            raise ValueError("required protected delivery rules missing")
        if any(p.get("required_review_thread_resolution") is not True
               or "squash" not in p.get("allowed_merge_methods", []) for p in pull):
            raise ValueError("pull request protection inconsistent")
        if not any(c.get("strict_required_status_checks_policy") is True
                   and any(s["context"] == "gate" for s in c["required_status_checks"]) for c in checks):
            raise ValueError("up-to-date gate not required")
        return "Protected immediate squash with up-to-date gate and resolved threads verified; queued auto-merge not required."

    def workflows():
        active = {w["path"] for w in forge.api("actions/workflows")["workflows"] if w["state"] == "active"}
        for name in ("gate", "feature-pipeline", "droid-review"):
            if f".github/workflows/{name}.yml" not in active:
                raise ValueError("required workflow inactive")
        review = forge.file(".github/workflows/droid-review.yml")
        match = re.search(r"^\s+types:\s*\[([^\]]+)\]", review, re.M)
        expected = {"opened", "reopened", "ready_for_review", "synchronize"}
        if not match or not expected.issubset({v.strip() for v in match[1].split(",")}):
            raise ValueError("review trigger missing")
        gate = forge.file(".github/workflows/gate.yml")
        if not re.search(r"^\s+pull_request:", gate, re.M):
            raise ValueError("gate PR trigger missing")
        return "Required workflows active and remote main PR/review triggers cover new heads."

    def reviews():
        prs = forge.read("pr", "list", "--repo", contract["repository"], "--state", "all",
                         "--limit", "10", "--json", "number,headRefOid")
        for pr in prs:
            comments = forge.api(f"issues/{pr['number']}/comments?per_page=100")
            if len(comments) >= 100:
                continue
            try:
                run_id = completed_review(forge, comments, pr["headRefOid"], pr["number"])
                return f"Actual trusted code/security review: https://github.com/{contract['repository']}/actions/runs/{run_id}"
            except ValueError:
                continue
        raise ValueError("recent review evidence unavailable")

    def key_presence():
        secrets = forge.api("actions/secrets")["secrets"]
        if not any(s["name"] == "FACTORY_API_KEY" for s in secrets):
            raise ValueError("Factory key metadata absent")
        return "FACTORY_API_KEY metadata present; validity is not inferred."

    check("identity", identity, "Verify the effective controller identity; do not fall back to a workflow-suppressing token.")
    check("repository-pr-events", repository, "Provide verifiable repository/PR write and downstream event capability.")
    check("project-access", project, "Grant the effective token access to the configured project.")
    check("branch-protection", protection, "Verify existing protected immediate delivery rules; do not bypass or change them automatically.")
    check("workflow-triggers", workflows, "Enable required workflows and ensure review runs on synchronize.")
    check("review-evidence", reviews, "Verify a real current-head code/security completion, not a skipped green job.")
    check("key-presence", key_presence, "Configure the Factory key using the protected secret UI.")


def key_smoke(report, contract):
    """Spend one model request only on explicit request, in a throwaway sandbox."""
    name = "key-validity"
    if not os.environ.get("FACTORY_API_KEY"):
        report.add(name, "blocked", "FACTORY_API_KEY is not set in this environment.",
                   "Provide the key through the protected secret store, never on the command line.")
        return
    droid = shutil.which(os.environ.get("FACTORY_DROID_BIN", "droid"))
    if not contract or not droid:
        report.add(name, "not-run", "Pinned image or Droid binary unavailable.",
                   "Resolve the local blockers first.")
        return
    # The key is passed by name only, so it never appears in argv or reports;
    # no repository is mounted, so the request cannot change project state.
    docker = os.environ.get("FACTORY_DOCKER_BIN", "docker")
    container = f"crust-factory-key-smoke-{uuid.uuid4().hex}"
    argv = sandbox(contract["image"], droid,
                   "--env", "HOME=/tmp/factory-smoke-home", "--env", "FACTORY_API_KEY",
                   "--env", "FACTORY_DROID_AUTO_UPDATE_ENABLED=false", name=container) + [
        "--entrypoint", "/bin/sh", contract["image"], "-c",
        'mkdir -m 700 "$HOME" && cd "$HOME" && exec /opt/droid exec -o json '
        '"Do not use tools or change anything. Reply exactly FACTORY_KEY_OK."']
    try:
        code, output = run(argv, timeout=120)
        lines = [line for line in output.splitlines() if line.startswith("{")]
        result = json.loads(lines[-1]) if lines else {}
        passed = (code == 0 and result.get("is_error") is False
                  and result.get("result", "").strip() == "FACTORY_KEY_OK")
    except (OSError, ValueError, subprocess.TimeoutExpired):
        passed = False
    finally:
        # Killing the Docker client on timeout leaves the daemon-owned container running.
        try:
            cleanup, _ = run([docker, "rm", "--force", container], timeout=15)
        except (OSError, ValueError, subprocess.TimeoutExpired):
            cleanup = 1
    if cleanup:
        passed = False
    report.add(name, "passed" if passed else "blocked",
               "Authenticated read-only model request succeeded; delivery is not validated by this."
               if passed else "Authenticated model request failed or returned an unexpected result.",
               "" if passed else "Verify the configured Factory key and network access to Factory.")


def assess(tree, mode, smoke=False):
    report = Report(mode)
    contract = offline(tree, report)
    if mode == "online":
        if contract:
            online(tree, report, contract)
        else:
            report.add("remote-checks", "not-run", "Local contract unavailable.",
                       "Resolve the local contract before remote checks.")
    if smoke:
        key_smoke(report, contract)
    else:
        report.add("key-validity", "not-run", "No authenticated model request was made.",
                   "Explicitly authorize a separate read-only key smoke check.", required=False)
    report.add("end-to-end-delivery", "not-run", "Configuration is not proof of completed autonomous delivery.",
               "Use an explicitly authorized disposable acceptance work-item.", required=False)
    return report.result()
