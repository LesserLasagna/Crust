"""Non-mutating factory readiness checks with explicit evidence states."""

import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
import uuid

from .contract import read_contract
from .process import run
from .forge import completed_review, Forge
from .protection import (NON_BLOCKING_PUSH_RULES, classic_blocks_direct_push,
                         matching_classic_rules, required_checks)


ATOMIC_DESTINATION_QUERY = (
    "query($owner:String!,$repo:String!){repository(owner:$owner,name:$repo){"
    "rulesets(first:50,includeParents:true){pageInfo{hasNextPage}nodes{databaseId enforcement "
    "bypassActors(first:50){pageInfo{hasNextPage}nodes{bypassMode organizationAdmin "
    "repositoryRoleName repositoryRoleDatabaseId deployKey enterpriseOwner enterpriseRole "
    "actor{__typename ... on Team{slug organization{login}} ... on App{slug name} "
    "... on User{login}}}}}}"
    "branchProtectionRules(first:50){pageInfo{hasNextPage}nodes{pattern isAdminEnforced "
    "requiresLinearHistory requiresApprovingReviews requiredApprovingReviewCount "
    "requiresCodeOwnerReviews requireLastPushApproval restrictsPushes requiresStatusChecks "
    "requiresCommitSignatures requiresConversationResolution requiresDeployments "
    "matchingRefs(first:100){pageInfo{hasNextPage}nodes{name}}}}}}")
from .quality import SECRETS, remove_owned_build, remove_owned_containers, volume_names
from .worker import ROOT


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
    env = {key: value for key, value in (os.environ if env is None else env).items()
           if key not in SECRETS}
    # Readiness assesses the validated pin, never a caller-selected image.
    env.pop("RDC_IMAGE", None)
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
    elif shutil.which("openspec"):
        report.add("command-openspec", "passed", "OpenSpec command available.")
    else:
        try:
            code, image = run([str(ROOT / "scripts/openspec"), "--print-image"],
                              timeout=30, budget=budget, env=env)
            if code or not image.strip():
                raise ValueError("trusted OpenSpec launcher did not resolve its fallback image")
            code, _ = run([os.environ.get("FACTORY_DOCKER_BIN", "docker"), "image", "inspect",
                           image.strip()], timeout=30, budget=budget, env=env)
            present = code == 0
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
    argv = shlex.split(command) if command else [str(ROOT / "scripts/in-container"),
                                                "--tree", str(tree), "just", "preflight"]
    if not contract or env.get("RUST_DEVCONTAINER") == "1":
        report.add("preflight", "blocked", "Validated manifest and enforced host sandbox required.",
                   "Resolve manifest failures and run readiness from the host.")
    elif not command and contract["image"] != read_contract(ROOT)["image"]:
        # The trusted launcher would assess its own image, not the validated target pin.
        report.add("preflight", "blocked", "Target image differs from the trusted preflight image.",
                   "Use a controller with the same validated image pin as the target checkout.")
    else:
        owner = uuid.uuid4().hex
        reports = None
        if not command:
            reports = tempfile.mkdtemp(prefix="crust-factory-preflight-reports-")
            env.update(RDC_OWNER=owner, COMPOSE_DISABLE_ENV_FILE="1", RDC_REPORTS=reports)
            env["RDC_CARGO_HOME_VOLUME"], env["RDC_GATE_TARGET_VOLUME"] = volume_names(owner)
        passed = False
        failure = False
        try:
            code, output = run(argv, cwd=tree, timeout=90, budget=budget, env=env)
            passed = code == 0 and "preflight: ready" in output.splitlines()
        except (OSError, ValueError, subprocess.TimeoutExpired):
            failure = True
        finally:
            if reports:
                try:
                    remove_owned_build(env.get("FACTORY_DOCKER_BIN", "docker"), owner, env=env)
                except (OSError, ValueError, subprocess.TimeoutExpired):
                    passed = False
                    failure = True
                finally:
                    shutil.rmtree(reports, ignore_errors=True)
        report.add("preflight", "passed" if passed else "not-run" if failure else "blocked",
                   "Pinned environment preflight passed." if passed
                   else "Preflight or owned-resource cleanup did not complete successfully.",
                   "" if passed else "Check runner availability and the bounded preflight command.")
    inference_isolation(report)
    return contract


def inference_isolation(report):
    """Tool-capable workers hold the reusable upstream key until inference is brokered."""
    report.add("worker-inference-isolation", "blocked",
               "Workers would receive the reusable FACTORY_API_KEY alongside shell tools and open "
               "egress; no brokered inference proxy exists.",
               "Provide brokered inference with restricted worker egress before autonomous execution.")


def sandbox(droid, *extra, name=None):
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
    owner = uuid.uuid4().hex
    argv = sandbox(droid, "--network", "none", "--env", "HOME=/tmp",
                   "--label", f"crust.factory.run={owner}",
                   name=f"crust-factory-droid-probe-{owner}") + [
        "--entrypoint", "/opt/droid", contract["image"], "--version"]
    passed = False
    try:
        code, _ = run(argv, timeout=60, budget=budget, env=env)
        passed = code == 0
    except (OSError, ValueError, subprocess.TimeoutExpired):
        passed = False
    finally:
        # Killing the Docker client on timeout or cancellation leaves the daemon-owned container running.
        try:
            remove_owned_containers(os.environ.get("FACTORY_DOCKER_BIN", "docker"), owner, env=env)
        except (OSError, ValueError, subprocess.TimeoutExpired):
            passed = False
    report.add("droid-in-image", "passed" if passed else "blocked",
               "Configured Droid binary executes in the pinned worker image." if passed
               else "Configured Droid binary cannot execute in the pinned worker image.",
               "" if passed else "Use a Droid build compatible with the pinned image; do not install a repair.")


def online(report, contract):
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
        required_checks(forge.api_paginated("rules/branches/main"))
        return "Protected immediate delivery with up-to-date gate and resolved threads verified; queued auto-merge not required."

    def atomic_destination():
        """Delivery updates refs/heads/main directly, so the controller identity must be allowed to."""
        login = forge.read("api", "user").get("login")
        if not login or login == "github-actions[bot]":
            raise ValueError("effective user identity unavailable")
        owner, repo = contract["repository"].split("/")
        rules = forge.api_paginated("rules/branches/main")
        blocking = [rule for rule in rules if rule.get("type") not in NON_BLOCKING_PUSH_RULES]
        if any(not isinstance(rule.get("ruleset_id"), int) or isinstance(rule.get("ruleset_id"), bool)
               for rule in blocking):
            raise ValueError("unidentified branch rule has no verifiable bypass evidence")
        ids = sorted({rule["ruleset_id"] for rule in blocking})
        value = forge.read("api", "graphql", "-f", f"query={ATOMIC_DESTINATION_QUERY}",
                           "-f", f"owner={owner}", "-f", f"repo={repo}")
        repository = value["data"]["repository"]
        rulesets_conn = repository["rulesets"]
        if rulesets_conn.get("pageInfo", {}).get("hasNextPage") is not False:
            raise ValueError("ruleset bypass readback exceeds its bound")
        by_id = {node.get("databaseId"): node for node in rulesets_conn["nodes"]}
        resolved = {}

        def repo_permission():
            if "permission" not in resolved:
                resolved["permission"] = forge.api(f"collaborators/{login}/permission")
            return resolved["permission"]

        for rule in matching_classic_rules(repository["branchProtectionRules"], "main"):
            if not classic_blocks_direct_push(rule):
                continue
            if rule.get("isAdminEnforced") is not False:
                raise ValueError("classic branch protection disallows direct ref updates")
            perm = repo_permission()
            if perm.get("permission") != "admin" and str(perm.get("role_name", "")).lower() != "admin":
                raise ValueError("controller identity lacks admin bypass for classic branch protection")

        def identity_matches(entry):
            if entry.get("organizationAdmin") is True:
                try:
                    membership = forge.read("api", f"orgs/{owner}/memberships/{login}")
                except ValueError:
                    return False
                return membership.get("role") == "admin" and membership.get("state") == "active"
            role_name = entry.get("repositoryRoleName")
            if role_name:
                role = str(repo_permission().get("role_name", "")).lower()
                expected = str(role_name).lower()
                return bool(role) and (role == expected or (role == "admin" and expected == "repository admin"))
            actor = entry.get("actor") or {}
            kind = actor.get("__typename")
            if kind == "User":
                return actor.get("login") == login
            if kind == "Team":
                actor_org = (actor.get("organization") or {}).get("login")
                if actor_org and actor_org != owner:
                    return False
                if "teams" not in resolved:
                    resolved["teams"] = forge.read_paginated("user/teams")
                return any(team.get("slug") == actor.get("slug")
                           and team.get("organization", {}).get("login") == owner
                           for team in resolved["teams"])
            if kind == "App":
                if "app" not in resolved:
                    try:
                        resolved["app"] = forge.read("api", "app")
                    except ValueError:
                        resolved["app"] = None
                app = resolved["app"]
                if not app:
                    return False
                return (bool(actor.get("slug")) and actor.get("slug") == app.get("slug")) or (
                    bool(actor.get("name")) and actor.get("name") == app.get("name"))
            return False

        for ruleset_id in ids:
            node = by_id.get(ruleset_id)
            if node is None:
                raise ValueError("ruleset bypass readback unavailable")
            if node.get("enforcement") != "ACTIVE":
                continue
            bypass_conn = node.get("bypassActors") or {}
            if bypass_conn.get("pageInfo", {}).get("hasNextPage") is not False:
                raise ValueError("ruleset bypass actor readback exceeds its bound")
            if not any(entry.get("bypassMode") == "ALWAYS" and identity_matches(entry)
                       for entry in bypass_conn.get("nodes", [])):
                raise ValueError("controller identity cannot bypass an active main-protecting ruleset")
        if not ids:
            return "No active ruleset or classic protection blocks the atomic main ref update."
        return ("Controller identity may update refs/heads/main under every active main-protecting "
                "ruleset and classic protection rule; the atomic destination guarantee is available.")

    def workflows():
        active = {w["path"] for w in forge.api("actions/workflows")["workflows"] if w["state"] == "active"}
        for name in ("gate", "feature-pipeline", "droid-review"):
            if f".github/workflows/{name}.yml" not in active:
                raise ValueError("required workflow inactive")
        review = forge.file(".github/workflows/droid-review.yml")
        match = re.search(r"^\s+types:\s*\[([^\]]+)\]", review, re.M)
        expected = {"opened", "edited", "reopened", "ready_for_review", "synchronize"}
        if not match or not expected.issubset({v.strip() for v in match[1].split(",")}):
            raise ValueError("review trigger missing")
        gate = forge.file(".github/workflows/gate.yml")
        if not re.search(r"^\s+pull_request:", gate, re.M):
            raise ValueError("gate PR trigger missing")
        return "Required workflows active and remote main PR/review triggers cover new heads."

    def reviews():
        prs = forge.read("pr", "list", "--repo", contract["repository"], "--state", "all",
                         "--limit", "10", "--json", "number,headRefOid,baseRefName,baseRefOid")
        for pr in prs:
            comments = forge.api(f"issues/{pr['number']}/comments?per_page=100")
            if len(comments) >= 100:
                continue
            try:
                run_id = completed_review(forge, comments, pr["headRefOid"], pr["number"],
                                               pr["baseRefName"], pr["baseRefOid"])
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
    check("atomic-merge-destination", atomic_destination,
          "Grant the controller identity an always-bypass on every active ruleset and classic protection rule restricting main updates.")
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
    argv = sandbox(droid,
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
            online(report, contract)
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
