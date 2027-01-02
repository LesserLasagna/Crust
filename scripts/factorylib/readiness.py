"""Non-mutating factory readiness checks with explicit evidence states."""

import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
import uuid

from .broker import container_sandbox_args, verify_topology
from .contract import read_contract
from .process import BudgetExhausted, Cancelled, run
from .forge import completed_review, Forge
from .protection import (NON_BLOCKING_PUSH_RULES, classic_blocks_beyond_push_allowlist,
                         classic_blocks_direct_push, classic_protection_selection,
                         main_classic_rules, required_checks, validated_connection)
from .quality import (SECRETS, orphaned_factory_volumes,
                      remove_owned_build, remove_owned_containers, volume_names)
from .worker import ROOT


ATOMIC_DESTINATION_QUERY = (
    "query($owner:String!,$repo:String!){repository(owner:$owner,name:$repo){"
    "rulesets(first:50,includeParents:true){pageInfo{hasNextPage}nodes{databaseId enforcement "
    "bypassActors(first:50){pageInfo{hasNextPage}nodes{bypassMode organizationAdmin "
    "repositoryRoleName actor{__typename ... on Team{slug organization{login}} "
    "... on User{login}}}}}}"
    + classic_protection_selection(
        "isAdminEnforced lockBranch requiresLinearHistory restrictsPushes "
        "requiresStatusChecks requiresConversationResolution requiresDeployments "
        "pushAllowances(first:50){pageInfo{hasNextPage}nodes{actor{__typename "
        "... on User{login} ... on Team{slug organization{login}}}}}")
    + "}}")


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
    trusted_image = False
    if not contract or env.get("RUST_DEVCONTAINER") == "1":
        report.add("preflight", "blocked", "Validated manifest and enforced host sandbox required.",
                   "Resolve manifest failures and run readiness from the host.")
    elif not command and contract["image"] != read_contract(ROOT)["image"]:
        # The trusted launcher would assess its own image, not the validated target pin.
        report.add("preflight", "blocked", "Target image differs from the trusted preflight image.",
                   "Use a controller with the same validated image pin as the target checkout.")
    else:
        trusted_image = True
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
    inference_isolation(report, contract, budget, env, trusted_image)
    orphaned_volumes(report, contract, budget, env)
    return contract


def orphaned_volumes(report, contract, budget=None, env=None):
    """Report per-run factory cache volumes an interrupted run left behind."""
    docker = shutil.which(os.environ.get("FACTORY_DOCKER_BIN", "docker"))
    if not contract:
        # An untrusted tree must not trigger Docker calls through readiness.
        report.add("orphaned-volumes", "not-run",
                   "A validated manifest is required before inspecting factory cache volumes.",
                   "Resolve the manifest blocker first.")
        return
    if not docker:
        report.add("orphaned-volumes", "not-run",
                   "Docker is unavailable to inspect factory cache volumes.",
                   "Use a runner with Docker provisioned; do not install a repair.")
        return
    try:
        orphans = orphaned_factory_volumes(docker, budget=budget, env=env)
    except (Cancelled, BudgetExhausted):
        raise
    except (ValueError, OSError, subprocess.TimeoutExpired) as error:
        report.add("orphaned-volumes", "blocked",
                   f"Factory cache volume usage could not be verified: {error}.",
                   "Inspect Docker volume state; do not remove volumes outside the factory naming scope.")
        return
    if orphans:
        remediation = "Remove exactly these with: scripts/factory-volumes cleanup " + " ".join(orphans)
        report.add("orphaned-volumes", "blocked",
                   "Unused per-run factory cache volumes remain: " + ", ".join(orphans) + ".",
                   remediation)
    else:
        report.add("orphaned-volumes", "passed", "No unused per-run factory cache volumes remain.")


def inference_isolation(report, contract, budget, env, trusted_image):
    """Verify per-run host-isolated internal network and credential-injecting broker without a model request."""
    docker = shutil.which(os.environ.get("FACTORY_DOCKER_BIN", "docker"))
    if not contract or not trusted_image:
        report.add("worker-inference-isolation", "not-run",
                   "Validated manifest matching the trusted controller image pin is required before verifying brokered worker isolation.",
                   "Resolve the manifest or trusted-image blocker first.")
        return
    if not docker:
        report.add("worker-inference-isolation", "blocked",
                   "Docker is required to verify per-run brokered inference isolation.",
                   "Use a runner with Docker provisioned; do not install a repair.")
        return
    try:
        verify_topology(contract["image"], docker=docker, budget=budget, env=env)
    except (Cancelled, BudgetExhausted):
        raise
    except (ValueError, OSError, subprocess.TimeoutExpired) as error:
        report.add("worker-inference-isolation", "blocked",
                   f"Per-run brokered inference topology failed verification: {error}.",
                   "Ensure Docker supports --internal networks with host IPv4 inhibition and the per-run broker passes verification.")
        return
    report.add("worker-inference-isolation", "passed",
               "Per-run host-isolated internal network, pinned-image PKI, allowlisted HTTPS CONNECT "
               "broker, and session-token isolation verified without a model request.")


def sandbox(droid, *extra, name=None):
    argv = [os.environ.get("FACTORY_DOCKER_BIN", "docker"), "run", "--rm", "--pull", "never"]
    if name:
        argv += ["--name", name]
    return argv + [
        *container_sandbox_args(256, "1g", 1, "/tmp:rw,exec,nosuid,nodev,size=256m,mode=1777"),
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
            remove_owned_containers(os.environ.get("FACTORY_DOCKER_BIN", "docker"), owner, env=env, local=False)
        except (OSError, ValueError, subprocess.TimeoutExpired):
            passed = False
    report.add("droid-in-image", "passed" if passed else "blocked",
               "Configured Droid binary executes in the pinned worker image." if passed
               else "Configured Droid binary cannot execute in the pinned worker image.",
               "" if passed else "Use a Droid build compatible with the pinned image; do not install a repair.")


def online(report, contract):
    forge = Forge(contract["repository"])
    snapshots = {}

    def snapshot(key, load):
        if key not in snapshots:
            try:
                snapshots[key] = (True, load())
            except Exception as error:
                snapshots[key] = (False, error)
        ok, value = snapshots[key]
        if not ok:
            raise value
        return value

    def main_rules_snapshot():
        return snapshot("main_rules", forge.main_rules)

    def effective_login():
        login = snapshot("user", lambda: forge.read("api", "user")).get("login")
        if not login or login == "github-actions[bot]":
            raise ValueError("effective user identity unavailable")
        return login

    def check(name, operation, remediation):
        try:
            evidence = operation()
            report.add(name, "passed", evidence)
        except (ValueError, OSError, KeyError, TypeError, subprocess.TimeoutExpired):
            report.add(name, "blocked", "Required remote evidence is unavailable or does not satisfy policy.",
                       remediation)

    def identity():
        effective_login()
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
        required_checks(main_rules_snapshot())
        return ("Protected immediate atomic delivery with up-to-date gate and resolved threads verified; "
                "queued auto-merge not required.")

    def atomic_destination():
        """Delivery updates refs/heads/main directly, so the controller identity must be allowed to."""
        login = effective_login()
        owner, repo = contract["repository"].split("/")
        rules = main_rules_snapshot()
        blocking = [rule for rule in rules if rule.get("type") not in NON_BLOCKING_PUSH_RULES]
        if any(not isinstance(rule.get("ruleset_id"), int) or isinstance(rule.get("ruleset_id"), bool)
               for rule in blocking):
            raise ValueError("unidentified branch rule has no verifiable bypass evidence")
        types_by_id = {}
        for rule in blocking:
            types_by_id.setdefault(rule["ruleset_id"], set()).add(rule.get("type"))
        ids = sorted(types_by_id)
        value = forge.read("api", "graphql", "-f", f"query={ATOMIC_DESTINATION_QUERY}",
                           "-f", f"owner={owner}", "-f", f"repo={repo}")
        if not isinstance(value, dict) or not isinstance(value.get("data"), dict):
            raise ValueError("ruleset bypass GraphQL response is malformed")
        repository = value["data"].get("repository")
        if not isinstance(repository, dict):
            raise ValueError("repository protection readback is unavailable")
        ruleset_nodes = validated_connection(repository.get("rulesets"), "ruleset bypass")
        by_id = {node.get("databaseId"): node for node in ruleset_nodes}
        resolved = {}

        def repo_permission():
            if "permission" not in resolved:
                resolved["permission"] = forge.api(f"collaborators/{login}/permission")
            return resolved["permission"]

        def actor_matches(actor):
            if not isinstance(actor, dict):
                return False
            kind = actor.get("__typename")
            if kind == "User":
                return actor.get("login") == login
            if kind == "Team":
                actor_org = (actor.get("organization") or {}).get("login")
                if actor_org and actor_org != owner:
                    return False
                if "teams" not in resolved:
                    resolved["teams"] = forge.read_paginated("user/teams")
                return any(isinstance(team, dict) and team.get("slug") == actor.get("slug")
                           and (team.get("organization") or {}).get("login") == owner
                           for team in resolved["teams"])
            return False

        for rule in main_classic_rules(repository.get("ref")):
            if not classic_blocks_direct_push(rule):
                continue
            if rule.get("lockBranch") is True:
                raise ValueError("classic branch protection locks main as read-only")
            if rule.get("requiresCommitSignatures") is True:
                raise ValueError("classic required commit signatures are incompatible with unsigned atomic merge commits")
            if not classic_blocks_beyond_push_allowlist(rule):
                allowances = validated_connection(rule.get("pushAllowances"), "classic push allowances")
                if any(actor_matches(entry.get("actor")) for entry in allowances):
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
            return actor_matches(entry.get("actor"))

        for ruleset_id in ids:
            node = by_id.get(ruleset_id)
            if node is None:
                raise ValueError("ruleset bypass readback unavailable")
            if node.get("enforcement") != "ACTIVE":
                raise ValueError("ruleset enforcement snapshot disagrees with active branch rules; re-run readiness")
            if "required_signatures" in types_by_id[ruleset_id]:
                raise ValueError("required commit signatures ruleset is incompatible with unsigned atomic merge commits")
            bypass_nodes = validated_connection(node.get("bypassActors"), "ruleset bypass actors")
            if not any(entry.get("bypassMode") == "ALWAYS" and identity_matches(entry)
                       for entry in bypass_nodes):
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

    def check_review_evidence():
        remediation = "Verify a real current-head code/security completion, not a skipped green job."
        workflow = ".github/workflows/droid-review.yml"
        try:
            prs = forge.read(
                "pr", "list", "--repo", contract["repository"], "--state", "open",
                "--limit", "10", "--json",
                "number,state,isDraft,isCrossRepository,author,headRefOid,baseRefName,baseRefOid",
            )
            dependabot = {"app/dependabot", "dependabot", "dependabot[bot]"}
            open_reviewable = [
                pr for pr in prs
                if pr.get("state", "OPEN") == "OPEN"
                and pr.get("baseRefName") == "main"
                and pr.get("isDraft") is not True
                and pr.get("isCrossRepository") is not True
                and (pr.get("author") or {}).get("login") not in dependabot
            ]
            stale_workflow = None
            main_workflow = None
            for pr in open_reviewable:
                try:
                    comments = forge.api(f"issues/{pr['number']}/comments?per_page=100")
                    if len(comments) >= 100:
                        continue
                    try:
                        run_id = completed_review(forge, comments, pr["headRefOid"], pr["number"],
                                                  "main", pr["baseRefOid"], require_resolved=False)
                        report.add(
                            "review-evidence", "passed",
                            f"Actual trusted code/security review: https://github.com/{contract['repository']}/actions/runs/{run_id}",
                        )
                        return
                    except ValueError:
                        if stale_workflow is not None or len(prs) >= 10:
                            continue
                        head_sha = pr.get("headRefOid")
                        base_sha = pr.get("baseRefOid")
                        if (not isinstance(head_sha, str) or not re.fullmatch(r"[a-f0-9]{40}", head_sha)
                                or not isinstance(base_sha, str) or not re.fullmatch(r"[a-f0-9]{40}", base_sha)):
                            continue
                        if main_workflow is None:
                            main_workflow = forge.file(workflow)
                        if forge.file(workflow, ref=head_sha) == main_workflow:
                            continue
                        run_id = completed_review(
                            forge, comments, head_sha, pr["number"],
                            "main", base_sha, require_resolved=False, workflow_ref=base_sha,
                        )
                        comparison = forge.read(
                            "api", f"repos/{contract['repository']}/compare/{base_sha}...main",
                            "--jq", "{status: .status}",
                        )
                        if isinstance(comparison, dict) and comparison.get("status") == "ahead":
                            stale_workflow = (pr["number"], run_id)
                except ValueError:
                    continue
            if stale_workflow is not None and len(prs) < 10:
                pr_number, run_id = stale_workflow
                report.add(
                    "review-evidence", "not-run",
                    f"Open PR #{pr_number} has a verified base-commit review "
                    f"https://github.com/{contract['repository']}/actions/runs/{run_id} "
                    f"without modifying {workflow}, but main updated {workflow} after the PR base; "
                    "delivery enforces strict current-main review evidence on the open PR before merge.",
                    "Refresh an open non-draft same-repo PR onto main to verify current-main review-evidence directly.",
                    required=False,
                )
                return
            if open_reviewable or len(prs) >= 10:
                report.add("review-evidence", "blocked", "recent review evidence unavailable", remediation)
                return
            # GitHub clears run.pull_requests once a PR closes or merges, so strict run-to-PR
            # provenance is unavailable when no open same-repo PR targeting main exists.
            report.add(
                "review-evidence", "not-run",
                "No open reviewable PR targeting main has GitHub run.pull_requests provenance "
                "(GitHub clears run.pull_requests after merge); delivery enforces strict "
                "current-head review evidence on the open PR before merge.",
                "Open a non-draft same-repo PR targeting main to verify review-evidence directly.",
                required=False,
            )
        except Exception as exc:
            report.add("review-evidence", "blocked", str(exc), remediation)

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
    check_review_evidence()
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
