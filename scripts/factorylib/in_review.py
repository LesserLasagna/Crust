"""Automated In Review PR discovery, review triggering, conflict handling, and safe auto-merge."""

from __future__ import annotations

import argparse
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Callable

from .forge import (
    Forge,
    ReviewEvidenceMissing,
    ReviewEvidencePending,
    completed_review_details,
    open_review_findings,
)
from .pr_review import (
    FALLBACK_COMMIT_RE,
    FALLBACK_HEAD_RE,
    default_repo,
    dependabot_rebase_state,
    extract_lean_review_findings,
    format_conflict_notice_comment,
    format_dependabot_rebase_comment,
    format_dependabot_review_comment,
    has_clean_claude_fallback_review,
    has_conflict_notice,
    has_dependabot_review_trigger,
    has_blocking_fallback_findings,
    is_dependabot_author,
    is_trusted_fallback_author,
    is_trusted_marker_author,
    is_unaddressed,
    latest_lean_and_addressed,
    normalize_pr,
    parse_fallback_marker,
    unaddressed_lean_review,
    validate_repo,
)
from .protection import validated_connection
from .quality import remove_orphaned_volumes

ROOT = Path(__file__).resolve().parents[2]
SHA_RE = re.compile(r"^[a-f0-9]{40}$")
FACTORY_DELIVERY_MARKER_RE = re.compile(
    r"<!--\s*crust-factory-delivery:v1\s+issue=[0-9]+\s+kind=(?:implementation|metadata)\s*-->"
)
TRUSTED_PERMISSIONS = frozenset({"admin", "maintain", "write"})
MAX_DEPENDABOT_REBASES = 3
MAX_PROJECT_PAGES = 10
DEFAULT_PROJECT_NUMBER = 4
DEFAULT_MAX_REVISIONS = 3
PR_VIEW_FIELDS = (
    "number,state,isDraft,headRefOid,baseRefName,baseRefOid,mergeable,"
    "mergeStateStatus,reviewDecision,isCrossRepository,author,body,"
    "closingIssuesReferences,statusCheckRollup"
)

PROJECT_ITEMS_QUERY = """query($owner: String!, $number: Int!, $cursor: String) {
  user(login: $owner) { projectV2(number: $number) {
    id field(name: "Status") { ... on ProjectV2SingleSelectField { id options { id name } } }
    items(first: 100, after: $cursor) { totalCount pageInfo { hasNextPage endCursor } nodes {
      id fieldValueByName(name: "Status") { ... on ProjectV2ItemFieldSingleSelectValue { name } }
      content { __typename
        ... on PullRequest { number state isDraft isCrossRepository repository { nameWithOwner } }
        ... on Issue { number state repository { nameWithOwner } }
      }
    }}
  }}
}"""

UPDATE_PROJECT_STATUS_MUTATION = """mutation($projectId: ID!, $itemId: ID!, $fieldId: ID!, $optionId: String!) {
  updateProjectV2ItemFieldValue(input: {projectId: $projectId, itemId: $itemId, fieldId: $fieldId, value: {singleSelectOptionId: $optionId}}) { projectV2Item { id } }
}"""

PR_THREADS_QUERY = """query($owner: String!, $repo: String!, $number: Int!) {
  repository(owner: $owner, name: $repo) { pullRequest(number: $number) {
    state headRefOid baseRefOid reviewDecision
    reviewThreads(first: 100) { pageInfo { hasNextPage } nodes { id isResolved path line } }
  }}
}"""

REVISION_MARKER_RE = re.compile(
    r"<!--\s*crust-in-review-revision:v1\s+head=([a-f0-9]{40})\s*-->"
)

RunFn = Callable[..., tuple[int, str]]


def _ref_matches_repo(ref: object, repository: str) -> bool:
    if not isinstance(ref, dict) or not isinstance(ref.get("number"), int) or ref["number"] < 1:
        return False
    repo_obj = ref.get("repository")
    if isinstance(repo_obj, dict):
        full_name = repo_obj.get("nameWithOwner")
        if isinstance(full_name, str) and full_name:
            return full_name.casefold() == repository.casefold()
        owner_obj = repo_obj.get("owner")
        owner_login = owner_obj.get("login") if isinstance(owner_obj, dict) else None
        name = repo_obj.get("name")
        if isinstance(owner_login, str) and isinstance(name, str) and owner_login and name:
            return f"{owner_login}/{name}".casefold() == repository.casefold()
        return False
    return True


def _closing_issue_numbers(pr: dict[str, object], repository: str) -> list[int]:
    refs = pr.get("closingIssuesReferences") or []
    return [int(r["number"]) for r in refs if _ref_matches_repo(r, repository)]


def _default_run(argv: list[str], *, timeout: int = 60, stdin_text: str | None = None) -> tuple[int, str]:
    try:
        proc = subprocess.run(argv, input=stdin_text, capture_output=True, text=True, timeout=timeout, check=False)
    except (OSError, subprocess.TimeoutExpired) as exc:
        return 1, str(exc)
    return proc.returncode, proc.stdout


def _extract_required_check_names(rules: object) -> list[str]:
    if not isinstance(rules, list):
        raise ValueError("branch rules readback is malformed")
    names: list[str] = []
    for rule in rules:
        if not isinstance(rule, dict):
            raise ValueError("branch rule entry is malformed")
        if rule.get("type") != "required_status_checks":
            continue
        params = rule.get("parameters") or {}
        if not isinstance(params, dict):
            raise ValueError("required_status_checks parameters are malformed")
        checks = params.get("required_status_checks") or []
        if not isinstance(checks, list):
            raise ValueError("required_status_checks list is malformed")
        for entry in checks:
            if not isinstance(entry, dict) or not isinstance(entry.get("context"), str):
                raise ValueError("required_status_checks entry is malformed")
            context = entry["context"].strip()
            if context and context not in names:
                names.append(context)
    return names


def _parse_rollup_status(rollup: object) -> tuple[dict[str, str], list[str], list[str]]:
    """Return (check_state_by_name, failing_names, pending_names) from statusCheckRollup."""
    if rollup is None:
        return {}, [], []
    if not isinstance(rollup, list):
        raise ValueError("statusCheckRollup readback is malformed")
    states: dict[str, str] = {}
    def _record_state(name: str, new_state: str) -> None:
        rank = {"SUCCESS": 0, "PENDING": 1, "FAILURE": 2}
        prev = states.get(name)
        if prev is None or rank[new_state] > rank[prev]:
            states[name] = new_state

    for item in rollup:
        if not isinstance(item, dict):
            continue
        typename = str(item.get("__typename") or "")
        if typename == "StatusContext" or ("context" in item and "state" in item):
            name = str(item.get("context") or "").strip()
            raw_state = str(item.get("state") or "").upper()
            if not name:
                continue
            if raw_state == "SUCCESS":
                _record_state(name, "SUCCESS")
            elif raw_state in ("PENDING", "EXPECTED", ""):
                _record_state(name, "PENDING")
            else:
                _record_state(name, "FAILURE")
        else:
            name = str(item.get("name") or "").strip()
            status = str(item.get("status") or "").upper()
            conclusion = str(item.get("conclusion") or "").upper()
            if not name:
                continue
            if status != "COMPLETED":
                _record_state(name, "PENDING")
            elif conclusion in ("SUCCESS", "NEUTRAL", "SKIPPED"):
                _record_state(name, "SUCCESS")
            else:
                _record_state(name, "FAILURE")
    failing = sorted(name for name, st in states.items() if st == "FAILURE")
    pending = sorted(name for name, st in states.items() if st == "PENDING")
    return states, failing, pending


def evaluate_ci_rollup(rollup: object, required_names: list[str]) -> tuple[bool, str]:
    states, failing, pending = _parse_rollup_status(rollup)
    if failing:
        return False, f"failing checks: {', '.join(failing)}"
    if pending:
        return False, f"pending checks: {', '.join(pending)}"
    missing = [name for name in required_names if states.get(name) != "SUCCESS"]
    if missing:
        return False, f"missing required checks: {', '.join(missing)}"
    if not required_names and not states:
        return False, "no CI checks reported"
    return True, "green"


def has_unaddressed_fallback_findings(comments: list[dict[str, object]], head_sha: str) -> bool:
    """Return True when the latest trusted Claude fallback review for head_sha has unaddressed findings."""
    _exact_lean, _latest_lean, latest_addressed_idx = latest_lean_and_addressed(comments, head_sha, "")
    latest_fallback: tuple[int, bool] | None = None
    for idx, comment in enumerate(comments):
        if not is_trusted_fallback_author(comment):
            continue
        body = str(comment.get("body") or "")
        marker = parse_fallback_marker(comment)
        if marker is not None:
            if marker[0] != head_sha:
                continue
            latest_fallback = (idx, marker[1] != "clean" or has_blocking_fallback_findings(body))
            continue
        if not FALLBACK_HEAD_RE.search(body):
            continue
        commit_match = FALLBACK_COMMIT_RE.search(body)
        if not commit_match or commit_match.group(1) != head_sha:
            continue
        latest_fallback = (idx, has_blocking_fallback_findings(body))
    if latest_fallback is None or not latest_fallback[1]:
        return False
    return is_unaddressed(latest_fallback[0], latest_addressed_idx)


def _revision_dispatch_state(comments: list[dict[str, object]], head_sha: str) -> tuple[int, bool]:
    """Return (total_trusted_dispatches, already_dispatched_for_head)."""
    total = 0
    for_head = False
    for comment in comments:
        if not is_trusted_marker_author(comment):
            continue
        body = str(comment.get("body") or "").lstrip()
        first = body.splitlines()[0].strip() if body else ""
        match = REVISION_MARKER_RE.fullmatch(first)
        if match:
            total += 1
            if match.group(1) == head_sha:
                for_head = True
    return total, for_head


def fetch_project_snapshot(
    forge: Forge, owner: str, project_number: int
) -> dict[str, object]:
    """Query ProjectV2 metadata and paginated items (up to 1000), failing closed on truncation."""
    cursor: str | None = None
    all_nodes: list[dict[str, object]] = []
    project_id = field_id = ""
    option_map: dict[str, str] = {}
    total_count = 0
    for _page in range(MAX_PROJECT_PAGES):
        args = ["api", "graphql", "-f", f"query={PROJECT_ITEMS_QUERY}", "-f", f"owner={owner}", "-F", f"number={project_number}"]
        if cursor:
            args.extend(["-f", f"cursor={cursor}"])
        payload = forge.read(*args)
        if not isinstance(payload, dict) or payload.get("errors"):
            raise ValueError(f"project #{project_number} GraphQL query failed")
        user_data = (payload.get("data") or {}).get("user")
        project = user_data.get("projectV2") if isinstance(user_data, dict) else None
        if not isinstance(project, dict):
            raise ValueError(f"project #{project_number} not found for owner {owner}")
        pid = project.get("id")
        status_field = project.get("field")
        items = project.get("items")
        if not isinstance(pid, str) or not isinstance(status_field, dict) or not isinstance(items, dict):
            raise ValueError(f"project #{project_number} payload is malformed")
        fid = status_field.get("id")
        options = status_field.get("options")
        if not isinstance(fid, str) or not isinstance(options, list):
            raise ValueError(f"project #{project_number} Status field is malformed")
        project_id = pid
        field_id = fid
        option_map = {
            str(o["name"]): str(o["id"])
            for o in options
            if isinstance(o, dict) and isinstance(o.get("name"), str) and isinstance(o.get("id"), str)
        }
        page_info = items.get("pageInfo")
        nodes = items.get("nodes")
        tc = items.get("totalCount")
        if not isinstance(page_info, dict) or not isinstance(nodes, list) or not isinstance(tc, int):
            raise ValueError(f"project #{project_number} items connection is malformed")
        total_count = tc
        all_nodes.extend(n for n in nodes if isinstance(n, dict))
        has_next = page_info.get("hasNextPage")
        if has_next is False:
            if total_count > len(all_nodes):
                raise ValueError(f"project #{project_number} items readback is truncated ({len(all_nodes)}/{total_count})")
            return {"project_id": project_id, "status_field_id": field_id, "options": option_map, "items": all_nodes}
        if has_next is not True:
            raise ValueError(f"project #{project_number} items pagination flag is malformed")
        end_cursor = page_info.get("endCursor")
        if not isinstance(end_cursor, str) or not end_cursor or end_cursor == cursor:
            raise ValueError(f"project #{project_number} items cursor is missing or stalled")
        cursor = end_cursor
    raise ValueError(f"project #{project_number} items readback is truncated (hasNextPage=true past {MAX_PROJECT_PAGES * 100})")


def discover_in_review_prs(
    forge: Forge,
    repository: str,
    owner: str,
    project_number: int,
    *,
    snapshot: dict[str, object] | None = None,
) -> list[int]:
    """Return sorted PR numbers for open same-repo PRs in Project Status == 'In Review'."""
    snap = snapshot if snapshot is not None else fetch_project_snapshot(forge, owner, project_number)
    repo_key = repository.casefold()
    pr_numbers: set[int] = set()
    in_review_issues: set[int] = set()
    for node in snap["items"]:  # type: ignore[union-attr]
        if not isinstance(node, dict):
            continue
        fv = node.get("fieldValueByName")
        status_name = str(fv.get("name") or "") if isinstance(fv, dict) else ""
        if status_name != "In Review":
            continue
        content = node.get("content")
        if not isinstance(content, dict):
            continue
        content_repo = content.get("repository")
        name_with_owner = (
            str(content_repo.get("nameWithOwner") or "").casefold()
            if isinstance(content_repo, dict)
            else ""
        )
        if name_with_owner != repo_key:
            continue
        typename = content.get("__typename")
        number = content.get("number")
        if not isinstance(number, int) or number < 1:
            continue
        if typename == "PullRequest":
            if (
                content.get("state") == "OPEN"
                and content.get("isDraft") is False
                and content.get("isCrossRepository") is False
            ):
                pr_numbers.add(number)
        elif typename == "Issue" and content.get("state") == "OPEN":
            in_review_issues.add(number)
    if in_review_issues:
        open_prs = forge.read(
            "pr", "list", "--repo", repository, "--state", "open", "--limit", "100",
            "--json", "number,isDraft,isCrossRepository,closingIssuesReferences",
        )
        if not isinstance(open_prs, list) or len(open_prs) >= 100:
            raise ValueError("open PR readback exceeds its bound while matching In Review issues")
        for pr in open_prs:
            if not isinstance(pr, dict) or pr.get("isDraft") is True or pr.get("isCrossRepository") is True:
                continue
            refs = pr.get("closingIssuesReferences") or []
            if not isinstance(refs, list):
                continue
            for ref in refs:
                if _ref_matches_repo(ref, repository) and ref.get("number") in in_review_issues:
                    num = pr.get("number")
                    if isinstance(num, int) and num > 0:
                        pr_numbers.add(num)
    return sorted(pr_numbers)


def sync_project_done(
    forge: Forge, repository: str, owner: str, project_number: int, pr_number: int, closing_issues: list[int]
) -> list[str]:
    """Set Project Status = Done on both the merged PR and linked closing issue(s), verifying readback."""
    snap = fetch_project_snapshot(forge, owner, project_number)
    done_option = snap["options"].get("Done")  # type: ignore[union-attr]
    if not isinstance(done_option, str) or not done_option:
        raise ValueError(f"project #{project_number} has no Done status option")
    repo_key = repository.casefold()
    issue_set = {num for num in closing_issues if isinstance(num, int) and num > 0}
    targets: list[tuple[str, str]] = []
    for node in snap["items"]:  # type: ignore[union-attr]
        if not isinstance(node, dict):
            continue
        item_id, content = node.get("id"), node.get("content")
        if not isinstance(item_id, str) or not isinstance(content, dict):
            continue
        content_repo = content.get("repository")
        full_name = str(content_repo.get("nameWithOwner") or "").casefold() if isinstance(content_repo, dict) else ""
        if full_name != repo_key:
            continue
        typename, number = content.get("__typename"), content.get("number")
        if typename == "PullRequest" and number == pr_number:
            targets.append((item_id, f"PR #{number}"))
        elif typename == "Issue" and number in issue_set:
            targets.append((item_id, f"Issue #{number}"))
    if not targets:
        return []
    for item_id, _label in targets:
        forge.read(
            "api", "graphql", "-f", f"query={UPDATE_PROJECT_STATUS_MUTATION}",
            "-f", f"projectId={snap['project_id']}", "-f", f"itemId={item_id}",
            "-f", f"fieldId={snap['status_field_id']}", "-f", f"optionId={done_option}",
        )
    verified = fetch_project_snapshot(forge, owner, project_number)
    statuses = {
        node["id"]: str((node.get("fieldValueByName") or {}).get("name") or "")
        for node in verified["items"]  # type: ignore[union-attr]
        if isinstance(node, dict) and isinstance(node.get("id"), str) and isinstance(node.get("fieldValueByName"), dict)
    }
    synced: list[str] = []
    for item_id, label in targets:
        if statuses.get(item_id) != "Done":
            raise ValueError(f"project #{project_number} readback failed for {label} (expected Done)")
        synced.append(label)
    return synced


def _is_owned_pr_dir(child: Path, pr_number: int) -> bool:
    marker = child / ".crust-in-review-pr"
    if marker.is_file() and not marker.is_symlink():
        try:
            return marker.read_text(encoding="utf-8").strip() == str(pr_number)
        except OSError:
            return False
    return False


def cleanup_owned_worktrees(
    worktree_root: Path | None,
    *,
    pr_number: int | None = None,
    repo_root: Path | None = None,
    run_fn: RunFn | None = None,
) -> tuple[list[str], list[str]]:
    """Safely remove only PR-owned non-symlink directories under worktree_root."""
    if worktree_root is None or pr_number is None or not worktree_root.exists():
        return [], []
    if worktree_root.is_symlink() or not worktree_root.is_dir():
        return [], [f"refused non-directory or symlink worktree_root: {worktree_root}"]
    runner = run_fn if run_fn is not None else _default_run
    removed: list[str] = []
    warnings: list[str] = []
    for child in sorted(worktree_root.iterdir()):
        if child.is_symlink():
            warnings.append(f"skipped symlink worktree entry: {child}")
            continue
        if not child.is_dir():
            continue
        if not _is_owned_pr_dir(child, pr_number):
            continue
        try:
            has_marker = (child / ".crust-in-review-pr").is_file() and not (child / ".crust-in-review-pr").is_symlink()
            if (child / ".git").exists() and repo_root is not None:
                code, out = runner(["git", "-C", str(repo_root), "worktree", "remove", str(child)], timeout=30)
                if code != 0:
                    warnings.append(f"failed to remove git worktree {child}: {out.strip()}")
                    continue
                removed.append(str(child))
            elif has_marker:
                shutil.rmtree(child)
                removed.append(str(child))
            else:
                warnings.append(f"skipped unmarked worktree dir: {child}")
        except OSError as exc:
            warnings.append(f"failed to remove {child}: {exc}")
    return removed, warnings


def _run_cleanup(
    *,
    no_cleanup: bool,
    worktree_root: Path | None,
    pr_number: int | None,
    docker_bin: str,
    remove_volumes_fn: Callable[[str], tuple[list[str], list[str]]],
    repo_root: Path | None = None,
    run_fn: RunFn | None = None,
) -> dict[str, object]:
    if no_cleanup:
        return {"worktrees_removed": [], "volumes_removed": [], "warnings": []}
    wt_removed, warnings = cleanup_owned_worktrees(
        worktree_root, pr_number=pr_number, repo_root=repo_root, run_fn=run_fn
    )
    vol_removed: list[str] = []
    try:
        removed, failed = remove_volumes_fn(docker_bin)
        vol_removed.extend(removed)
        for name in failed:
            warnings.append(f"failed to remove orphaned Docker volume: {name}")
    except (OSError, ValueError, RuntimeError) as exc:
        warnings.append(f"docker volume cleanup skipped: {exc}")
    return {"worktrees_removed": wt_removed, "volumes_removed": vol_removed, "warnings": warnings}


class InReviewProcessor:
    """Orchestrates automated In Review PR processing under strict trust boundaries."""

    def __init__(
        self, repository: str, *, owner: str | None = None, project_number: int = DEFAULT_PROJECT_NUMBER,
        actor: str | None = None, dry_run: bool = False, no_merge: bool = False,
        require_lean_review: bool = False, max_revisions: int = DEFAULT_MAX_REVISIONS,
        no_cleanup: bool = False, worktree_root: Path | None = None, revision_cmd: str | None = None,
        forge: Forge | None = None, run_fn: RunFn | None = None, gh_bin: str | None = None,
        docker_bin: str | None = None,
        remove_volumes_fn: Callable[[str], tuple[list[str], list[str]]] | None = None,
        lean_review_script: Path | None = None,
    ) -> None:
        self.owner_repo_owner, self.repo_name = validate_repo(repository)
        self.repository, self.owner = f"{self.owner_repo_owner}/{self.repo_name}", owner or self.owner_repo_owner
        self.project_number, self.actor, self.dry_run, self.no_merge = project_number, actor, dry_run, no_merge
        self.require_lean_review, self.max_revisions, self.no_cleanup = require_lean_review, max_revisions, no_cleanup
        self.worktree_root, self.revision_cmd = worktree_root, revision_cmd
        self.gh_bin, self.docker_bin = gh_bin or os.environ.get("FACTORY_GH_BIN", "gh"), docker_bin or os.environ.get("FACTORY_DOCKER_BIN", "docker")
        self.forge = forge if forge is not None else Forge(self.repository)
        self.run_fn: RunFn = run_fn if run_fn is not None else _default_run
        self.remove_volumes_fn = remove_volumes_fn if remove_volumes_fn is not None else remove_orphaned_volumes
        self.lean_review_script = lean_review_script or (ROOT / "scripts" / "pr-lean-review")

    def verify_maintainer_authority(self) -> str:
        """Confirm the acting token login matches --actor (if given) and holds write permission."""
        code, output = self.run_fn([self.gh_bin, "api", "user", "--jq", ".login"], timeout=30)
        resolved = output.strip()
        if code != 0 or not resolved:
            raise ValueError("cannot resolve acting GitHub login; refusing to mutate")
        if self.actor and resolved != self.actor:
            raise ValueError(
                f"acting token login '{resolved}' does not match requested --actor '{self.actor}'"
            )
        actor = resolved
        if not re.fullmatch(r"[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?(?:\[bot\])?", actor):
            raise ValueError(f"invalid acting GitHub login: {actor!r}")
        code, perm_out = self.run_fn(
            [self.gh_bin, "api", f"repos/{self.repository}/collaborators/{actor}/permission", "--jq", ".permission"],
            timeout=30,
        )
        permission = perm_out.strip().lower()
        if code != 0 or permission not in TRUSTED_PERMISSIONS:
            raise ValueError(f"actor '{actor}' lacks maintainer write permission on {self.repository} (permission={permission or 'unknown'})")
        return actor

    def _fetch_pr_view(self, pr_number: int) -> dict[str, object]:
        data = self.forge.read("pr", "view", str(pr_number), "--repo", self.repository, "--json", PR_VIEW_FIELDS)
        if not isinstance(data, dict):
            raise ValueError(f"PR #{pr_number} metadata readback is malformed")
        return data

    def _fetch_pr_threads(self, pr_number: int) -> tuple[dict[str, object], list[dict[str, object]]]:
        payload = self.forge.read(
            "api", "graphql", "-f", f"query={PR_THREADS_QUERY}",
            "-f", f"owner={self.owner_repo_owner}", "-f", f"repo={self.repo_name}", "-F", f"number={pr_number}",
        )
        if not isinstance(payload, dict) or payload.get("errors"):
            raise ValueError(f"PR #{pr_number} reviewThreads GraphQL query failed")
        data = payload.get("data")
        repo_data = data.get("repository") if isinstance(data, dict) else None
        pr_data = repo_data.get("pullRequest") if isinstance(repo_data, dict) else None
        if not isinstance(pr_data, dict):
            raise ValueError(f"PR #{pr_number} not found in {self.repository}")
        return pr_data, validated_connection(pr_data.get("reviewThreads"), "review threads")

    def _post_comment(self, pr_number: int, body: str) -> None:
        code, _out = self.run_fn(
            [self.gh_bin, "api", "--method", "POST", f"repos/{self.repository}/issues/{pr_number}/comments", "-f", f"body={body}"],
            timeout=30,
        )
        if code != 0:
            raise ValueError(f"failed to post comment on PR #{pr_number}")

    def _run_lean_review(self, pr_number: int) -> tuple[int, str]:
        argv = [str(self.lean_review_script), str(pr_number), "--repo", self.repository]
        if self.require_lean_review:
            argv.append("--require-claude")
        return self.run_fn(argv, timeout=300)

    def _dispatch_revision(self, pr_number: int, head_sha: str, base_sha: str, findings: list[str]) -> tuple[int, str]:
        assert self.revision_cmd is not None
        argv = shlex.split(self.revision_cmd)
        if not argv:
            raise ValueError("revision command is empty")
        payload = json.dumps({"repository": self.repository, "pr": pr_number, "head_sha": head_sha, "base_sha": base_sha, "untrusted": True, "findings": findings[:24]})
        return self.run_fn(argv, timeout=300, stdin_text=payload)

    def _merge_pr(self, pr_number: int, head_sha: str) -> None:
        code, _out = self.run_fn(
            [self.gh_bin, "pr", "merge", str(pr_number), "--repo", self.repository, "--squash", "--delete-branch", "--match-head-commit", head_sha],
            timeout=60,
        )
        if code != 0:
            raise ValueError(f"failed to squash-merge PR #{pr_number} @ {head_sha[:7]}")

    def process_pr(self, pr_number: int) -> dict[str, object]:
        result: dict[str, object] = {"pr": pr_number, "repository": self.repository, "action": "unknown"}
        pr = self._fetch_pr_view(pr_number)
        if pr.get("state") == "MERGED":
            if not self.dry_run and not FACTORY_DELIVERY_MARKER_RE.search(str(pr.get("body") or "")):
                closing_issues = _closing_issue_numbers(pr, self.repository)
                try:
                    synced = sync_project_done(
                        self.forge, self.repository, self.owner, self.project_number, pr_number, closing_issues
                    )
                    if synced:
                        result["action"] = "merged_synced"
                        result["project_synced"] = synced
                        return result
                except (ValueError, RuntimeError, KeyError, TypeError, OSError) as exc:
                    result["action"] = "error"
                    result["project_sync_error"] = str(exc)
                    return result
            result["action"] = "skipped_closed"
            return result
        if pr.get("state") != "OPEN":
            result["action"] = "skipped_closed"
            return result
        if pr.get("isDraft") is True:
            result["action"] = "skipped_draft"
            return result
        if pr.get("baseRefName") != "main":
            result["action"] = "skipped_base"
            return result
        if pr.get("isCrossRepository") is not False:
            result["action"] = "skipped_cross_repo"
            return result
        head_sha = str(pr.get("headRefOid") or "")
        base_sha = str(pr.get("baseRefOid") or "")
        if not SHA_RE.fullmatch(head_sha) or not SHA_RE.fullmatch(base_sha):
            raise ValueError(f"PR #{pr_number} has invalid head/base SHA")
        result["head_sha"] = head_sha
        result["base_sha"] = base_sha

        body = str(pr.get("body") or "")
        if FACTORY_DELIVERY_MARKER_RE.search(body):
            result["action"] = "delegated_factory"
            return result

        comments = self.forge.fetch_issue_comments(pr_number)
        is_dependabot = is_dependabot_author(pr.get("author"))
        result["dependabot"] = is_dependabot

        mergeable = str(pr.get("mergeable") or "").upper()
        merge_state = str(pr.get("mergeStateStatus") or "").upper()
        if mergeable == "CONFLICTING" or merge_state == "DIRTY":
            if is_dependabot:
                requested_pair, total_rebases = dependabot_rebase_state(comments, head_sha, base_sha)
                if requested_pair:
                    result["action"] = "waiting_rebase"
                    return result
                if total_rebases >= MAX_DEPENDABOT_REBASES:
                    result["action"] = "conflict_blocked"
                    result["reason"] = f"reached Dependabot rebase cap ({MAX_DEPENDABOT_REBASES})"
                    return result
                if not self.dry_run:
                    self._post_comment(pr_number, format_dependabot_rebase_comment(head_sha, base_sha))
                result["action"] = "rebase_requested"
                return result
            if has_conflict_notice(comments, head_sha, base_sha):
                result["action"] = "conflict_pending"
                return result
            if not self.dry_run:
                self._post_comment(pr_number, format_conflict_notice_comment(head_sha, base_sha))
            result["action"] = "conflict_flagged"
            return result

        exact_lean, _latest_lean, _latest_addr = latest_lean_and_addressed(comments, head_sha, base_sha)
        if exact_lean is None:
            if self.dry_run:
                result["would_run_lean_review"] = True
            else:
                code, _out = self._run_lean_review(pr_number)
                if code != 0:
                    result["action"] = "lean_review_error"
                    result["reason"] = f"pr-lean-review exited {code}"
                    return result
                comments = self.forge.fetch_issue_comments(pr_number)
                exact_lean, _latest_lean, _latest_addr = latest_lean_and_addressed(comments, head_sha, base_sha)

        required_names = _extract_required_check_names(self.forge.main_rules())
        ci_green, ci_detail = evaluate_ci_rollup(pr.get("statusCheckRollup"), required_names)
        result["ci"] = ci_detail

        droid_state = None
        droid_resolved = True
        droid_status = "missing"
        try:
            _run_id, droid_state, droid_resolved = completed_review_details(
                self.forge, comments, head_sha, pr_number, "main", base_sha, require_resolved=False
            )
            droid_status = "clean" if droid_resolved else "findings"
        except ReviewEvidencePending:
            droid_status = "pending"
        except ReviewEvidenceMissing:
            droid_status = "missing"
        fallback_clean = has_clean_claude_fallback_review(comments, head_sha)
        result["droid_review"] = droid_status
        result["claude_fallback_clean"] = fallback_clean

        if is_dependabot and ci_green and droid_status == "missing" and not fallback_clean:
            if has_dependabot_review_trigger(comments, head_sha):
                result["action"] = "waiting_review"
                return result
            if not self.dry_run:
                self._post_comment(pr_number, format_dependabot_review_comment(head_sha))
            result["action"] = "review_triggered"
            return result

        pr_data, threads = self._fetch_pr_threads(pr_number)
        unresolved = [t for t in threads if isinstance(t, dict) and t.get("isResolved") is not True]
        changes_requested = pr_data.get("reviewDecision") == "CHANGES_REQUESTED"
        lean_open = unaddressed_lean_review(comments, head_sha, base_sha)
        fallback_open = has_unaddressed_fallback_findings(comments, head_sha)

        if unresolved or changes_requested or lean_open or fallback_open or droid_status == "findings":
            actionable: list[str] = []
            if droid_status == "findings" and droid_state is not None:
                actionable.extend(open_review_findings(droid_state))
            if lean_open:
                actionable.extend(extract_lean_review_findings(comments, head_sha, base_sha))
            result["unresolved_threads"] = len(unresolved)
            result["changes_requested"] = changes_requested
            result["findings_count"] = len(actionable)
            if self.revision_cmd and actionable and pr.get("isCrossRepository") is not True:
                dispatched, dispatched_head = _revision_dispatch_state(comments, head_sha)
                if dispatched_head:
                    result["action"] = "revision_pending"
                    return result
                if dispatched >= self.max_revisions:
                    result["action"] = "revision_budget_exhausted"
                    return result
                if not self.dry_run:
                    code, _out = self._dispatch_revision(pr_number, head_sha, base_sha, actionable)
                    if code != 0:
                        result["action"] = "revision_error"
                        return result
                    self._post_comment(
                        pr_number,
                        f"<!-- crust-in-review-revision:v1 head={head_sha} -->\n"
                        f"Dispatching bounded review revision attempt {dispatched + 1}/{self.max_revisions}.",
                    )
                result["action"] = "revision_dispatched"
                return result
            result["action"] = "findings_pending"
            return result

        if not ci_green:
            result["action"] = "waiting_ci"
            return result
        if droid_status == "pending" or (droid_status != "clean" and not fallback_clean):
            result["action"] = "waiting_review"
            return result
        if self.require_lean_review and exact_lean is None:
            result["action"] = "waiting_lean_review"
            return result
        if merge_state not in ("CLEAN", "HAS_HOOKS") or mergeable != "MERGEABLE":
            result["action"] = "not_mergeable"
            result["reason"] = f"mergeable={mergeable}, mergeStateStatus={merge_state}"
            return result

        if self.dry_run or self.no_merge:
            result["action"] = "ready_to_merge"
            return result

        # Pre-merge live TOCTOU re-check on PR state, marker, CI, review, threads, and comments.
        live_pr = self._fetch_pr_view(pr_number)
        live_data, live_threads = self._fetch_pr_threads(pr_number)
        live_comments = self.forge.fetch_issue_comments(pr_number)
        live_unresolved = [t for t in live_threads if isinstance(t, dict) and t.get("isResolved") is not True]
        live_ci_green, _live_ci_detail = evaluate_ci_rollup(
            live_pr.get("statusCheckRollup"), required_names
        )
        live_droid_clean = False
        live_droid_findings = False
        live_droid_pending = False
        try:
            _lr_id, _lr_state, lr_resolved = completed_review_details(
                self.forge, live_comments, head_sha, pr_number, "main", base_sha, require_resolved=False
            )
            live_droid_clean = bool(lr_resolved)
            live_droid_findings = not lr_resolved
        except ReviewEvidencePending:
            live_droid_pending = True
        except ReviewEvidenceMissing:
            live_droid_clean = False
        live_fallback_clean = has_clean_claude_fallback_review(live_comments, head_sha)
        if (
            live_pr.get("state") != "OPEN"
            or live_pr.get("isDraft") is not False
            or live_pr.get("isCrossRepository") is not False
            or live_pr.get("baseRefName") != "main"
            or live_pr.get("headRefOid") != head_sha
            or live_pr.get("baseRefOid") != base_sha
            or FACTORY_DELIVERY_MARKER_RE.search(str(live_pr.get("body") or ""))
            or str(live_pr.get("mergeable") or "").upper() != "MERGEABLE"
            or str(live_pr.get("mergeStateStatus") or "").upper() not in ("CLEAN", "HAS_HOOKS")
            or not live_ci_green
            or live_droid_findings
            or live_droid_pending
            or (not live_droid_clean and not live_fallback_clean)
            or live_data.get("reviewDecision") == "CHANGES_REQUESTED"
            or live_unresolved
            or unaddressed_lean_review(live_comments, head_sha, base_sha)
            or has_unaddressed_fallback_findings(live_comments, head_sha)
        ):
            result["action"] = "toctou_drift"
            return result

        self._merge_pr(pr_number, head_sha)
        result["action"] = "merged"
        try:
            result["project_synced"] = sync_project_done(
                self.forge, self.repository, self.owner, self.project_number, pr_number, _closing_issue_numbers(live_pr, self.repository)
            )
        except (ValueError, RuntimeError, KeyError, TypeError, OSError) as exc:
            result["project_synced"] = []
            result["project_sync_error"] = str(exc)
        result["cleanup"] = _run_cleanup(
            no_cleanup=self.no_cleanup,
            worktree_root=self.worktree_root,
            pr_number=pr_number,
            docker_bin=self.docker_bin,
            remove_volumes_fn=self.remove_volumes_fn,
            repo_root=ROOT,
            run_fn=self.run_fn,
        )
        return result


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Automate In Review PR processing (lean-review, Dependabot triggers, conflicts, auto-merge)."
    )
    parser.add_argument("prs", nargs="*", help="Pull request number(s) to process")
    parser.add_argument("--all", action="store_true", help="Discover all In Review PRs on the project board")
    parser.add_argument("--repo", default=default_repo())
    parser.add_argument("--owner", help="ProjectV2 owner login (defaults to repository owner)")
    parser.add_argument("--project", type=int, default=DEFAULT_PROJECT_NUMBER)
    parser.add_argument("--actor", help="Explicit GitHub login to verify write permission")
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--no-merge", action="store_true")
    parser.add_argument("--require-lean-review", action="store_true")
    parser.add_argument("--max-revisions", type=int, default=DEFAULT_MAX_REVISIONS)
    parser.add_argument("--no-cleanup", action="store_true")
    parser.add_argument("--worktree-root", type=Path)
    parser.add_argument("--revision-cmd", help="Optional bounded revision command reading JSON on stdin")
    parser.add_argument("--json", action="store_true", dest="as_json")
    return parser.parse_args(argv)


def format_results(results: list[dict[str, object]]) -> str:
    if not results:
        return "process-in-review: no matching In Review PRs"
    lines = []
    for item in results:
        head = str(item.get("head_sha") or "")[:7]
        suffix = f" @ {head}" if head else ""
        reason = f" ({item['reason']})" if item.get("reason") else ""
        lines.append(f"process-in-review: PR #{item['pr']}{suffix} -> {item['action']}{reason}")
    return "\n".join(lines)


def main(argv: list[str]) -> int:
    try:
        args = parse_args(argv)
        owner_default, repo_name = validate_repo(args.repo)
        if not args.all and not args.prs:
            raise ValueError("specify one or more PR numbers or pass --all")
        if args.project < 1:
            raise ValueError("project number must be >= 1")
        if args.max_revisions < 0:
            raise ValueError("max-revisions must be >= 0")
        pr_numbers = [normalize_pr(raw) for raw in args.prs]
    except (ValueError, SystemExit) as exc:
        if isinstance(exc, SystemExit):
            return int(exc.code) if isinstance(exc.code, int) else 2
        print(f"process-in-review: {exc}", file=sys.stderr)
        return 2

    repo = f"{owner_default}/{repo_name}"
    processor = InReviewProcessor(
        repo, owner=args.owner or owner_default, project_number=args.project, actor=args.actor,
        dry_run=args.dry_run, no_merge=args.no_merge, require_lean_review=args.require_lean_review,
        max_revisions=args.max_revisions, no_cleanup=args.no_cleanup,
        worktree_root=args.worktree_root, revision_cmd=args.revision_cmd,
    )
    try:
        if not args.dry_run:
            processor.verify_maintainer_authority()
        if args.all:
            discovered = discover_in_review_prs(
                processor.forge, processor.repository, processor.owner, processor.project_number
            )
            pr_numbers = sorted(set(pr_numbers) | set(discovered))
        results: list[dict[str, object]] = []
        for pr in pr_numbers:
            try:
                results.append(processor.process_pr(pr))
            except (ValueError, RuntimeError, KeyError, TypeError, OSError) as exc:
                results.append({"pr": pr, "repository": repo, "action": "error", "reason": str(exc)})
    except (ValueError, RuntimeError, KeyError, TypeError, OSError) as exc:
        print(f"process-in-review: {exc}", file=sys.stderr)
        return 1

    if args.as_json:
        print(json.dumps({"repository": repo, "results": results}, indent=2))
    else:
        print(format_results(results))
    error_actions = {"lean_review_error", "revision_error", "conflict_blocked", "error"}
    has_error = any(
        r.get("action") in error_actions or bool(r.get("project_sync_error")) for r in results
    )
    return 1 if has_error else 0
