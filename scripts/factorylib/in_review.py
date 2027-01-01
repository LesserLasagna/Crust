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
    ReviewEvidenceFailed,
    ReviewEvidenceMissing,
    ReviewEvidencePending,
    completed_claude_fallback_review,
    completed_review_details,
    completed_tagged_dependabot_review,
    fetch_head_check_runs,
    fetch_head_commit_statuses,
    open_review_findings,
    select_latest_check_run,
)
from .pr_review import (
    default_repo,
    dependabot_rebase_state,
    extract_lean_review_findings,
    fetch_pr_threads,
    format_conflict_notice_comment,
    format_dependabot_rebase_comment,
    format_dependabot_review_comment,
    has_conflict_notice,
    has_dependabot_review_trigger,
    has_unaddressed_fallback_findings,
    has_write_permission,
    is_dependabot_author,
    is_trusted_marker_author,
    latest_lean_and_addressed,
    normalize_pr,
    post_pr_comment,
    pr_lock,
    unaddressed_lean_review,
    validate_repo,
)
from .process import install_termination_handlers, run as process_run
from .quality import remove_orphaned_volumes

ROOT = Path(__file__).resolve().parents[2]
SHA_RE = re.compile(r"^[a-f0-9]{40}$")
FACTORY_DELIVERY_MARKER_RE = re.compile(
    r"<!--\s*crust-factory-delivery:v1\s+issue=[0-9]+\s+kind=(?:implementation|metadata)\s*-->"
)
REVISION_MARKER_RE = re.compile(r"<!--\s*crust-in-review-revision:v1\s+head=([a-f0-9]{40})\s*-->")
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
        ... on Issue { number state repository { nameWithOwner }
          closedByPullRequestsReferences(first: 10, includeClosedPrs: true) { nodes { number state isCrossRepository repository { nameWithOwner } } }
        }
      }
    }}
  }}
}"""
UPDATE_PROJECT_STATUS_MUTATION = """mutation($projectId: ID!, $itemId: ID!, $fieldId: ID!, $optionId: String!) {
  updateProjectV2ItemFieldValue(input: {projectId: $projectId, itemId: $itemId, fieldId: $fieldId, value: {singleSelectOptionId: $optionId}}) { projectV2Item { id } }
}"""

RunFn = Callable[..., tuple[int, str]]


def _run_cmd(argv: list[str], *, timeout: int = 60, stdin_text: str | None = None) -> tuple[int, str]:
    try:
        return process_run(argv, timeout=timeout, separate_stderr=True, stdin_text=stdin_text)
    except (OSError, subprocess.TimeoutExpired, ValueError) as exc:
        return 1, str(exc)


def _ref_matches_repo(ref: object, repository: str) -> bool:
    if not isinstance(ref, dict) or not isinstance(ref.get("number"), int) or ref["number"] < 1:
        return False
    repo_obj = ref.get("repository")
    if not isinstance(repo_obj, dict):
        return False
    full_name = repo_obj.get("nameWithOwner")
    if isinstance(full_name, str) and full_name:
        return full_name.casefold() == repository.casefold()
    owner_obj = repo_obj.get("owner")
    owner_login = owner_obj.get("login") if isinstance(owner_obj, dict) else None
    name = repo_obj.get("name")
    if isinstance(owner_login, str) and isinstance(name, str) and owner_login and name:
        return f"{owner_login}/{name}".casefold() == repository.casefold()
    return False


def _closing_issue_numbers(pr: dict[str, object], repository: str) -> list[int]:
    refs = pr.get("closingIssuesReferences") or []
    return [int(r["number"]) for r in refs if _ref_matches_repo(r, repository)]


def _extract_required_checks(rules: object) -> list[dict[str, object]]:
    if not isinstance(rules, list):
        raise ValueError("branch rules readback is malformed")
    reqs: list[dict[str, object]] = []
    seen: set[tuple[str, int | None]] = set()
    for rule in rules:
        if not isinstance(rule, dict):
            raise ValueError("branch rule entry is malformed")
        if rule.get("type") != "required_status_checks":
            continue
        checks = (rule.get("parameters") or {}).get("required_status_checks") or []
        if not isinstance(checks, list):
            raise ValueError("required_status_checks list is malformed")
        for entry in checks:
            if not isinstance(entry, dict) or not isinstance(entry.get("context"), str):
                raise ValueError("required_status_checks entry is malformed")
            ctx = entry["context"].strip()
            integ = entry.get("integration_id")
            if integ is not None and (not isinstance(integ, int) or isinstance(integ, bool)):
                raise ValueError("required_status_checks integration_id is malformed")
            key = (ctx, integ)
            if ctx and key not in seen:
                seen.add(key)
                reqs.append({"context": ctx, "integration_id": integ})
    return reqs


def _rollup_item_state(item: dict[str, object]) -> tuple[str, str]:
    if item.get("__typename") == "StatusContext" or ("context" in item and "state" in item):
        name, raw = str(item.get("context") or "").strip(), str(item.get("state") or "").upper()
        st = "SUCCESS" if raw == "SUCCESS" else ("PENDING" if raw in ("PENDING", "EXPECTED", "") else "FAILURE")
    else:
        name, status, conc = str(item.get("name") or "").strip(), str(item.get("status") or "").upper(), str(item.get("conclusion") or "").upper()
        st = "PENDING" if status != "COMPLETED" else ("SUCCESS" if conc in ("SUCCESS", "NEUTRAL", "SKIPPED") else "FAILURE")
    return name, st


def _parse_rollup_status(rollup: object) -> tuple[dict[str, str], list[str], list[str]]:
    if rollup is None:
        return {}, [], []
    if not isinstance(rollup, list):
        raise ValueError("statusCheckRollup readback is malformed")
    states: dict[str, str] = {}
    rank = {"SUCCESS": 0, "PENDING": 1, "FAILURE": 2}
    for item in rollup:
        if not isinstance(item, dict):
            continue
        name, st = _rollup_item_state(item)
        if name and (name not in states or rank[st] > rank[states[name]]):
            states[name] = st
    return states, sorted(n for n, s in states.items() if s == "FAILURE"), sorted(n for n, s in states.items() if s == "PENDING")


_BOT_LOGIN_RE = re.compile(r"^([A-Za-z0-9-]+)\[bot\]$")


def _status_order_key(status: dict[str, object], index: int) -> tuple[str, int, int]:
    stamp = str(status.get("created_at") or status.get("updated_at") or "")
    status_id = status.get("id") if isinstance(status.get("id"), int) else 0
    return (stamp, status_id, -index)


def _source_bound_check_ok(
    ctx: str,
    integration_id: int,
    *,
    check_runs: list[dict[str, object]] | None,
    commit_statuses: list[dict[str, object]] | None,
    head_sha: str | None,
    resolve_app_id: Callable[[str], int | None] | None,
) -> bool:
    saw_source = False
    if check_runs is not None and head_sha:
        latest_run = select_latest_check_run(
            check_runs, context=ctx, head_sha=head_sha, integration_id=integration_id
        )
        if latest_run is not None:
            saw_source = True
            if _rollup_item_state(latest_run)[1] != "SUCCESS":
                return False
    if commit_statuses is not None and resolve_app_id is not None:
        matching_statuses: list[tuple[tuple[str, int, int], dict[str, object]]] = []
        unknown_by_slug: dict[str, list[tuple[tuple[str, int, int], dict[str, object]]]] = {}
        for idx, status in enumerate(commit_statuses):
            if not isinstance(status, dict) or status.get("context") != ctx:
                continue
            creator = status.get("creator")
            if not isinstance(creator, dict) or creator.get("type") != "Bot":
                continue
            login_match = _BOT_LOGIN_RE.fullmatch(str(creator.get("login") or ""))
            if not login_match:
                continue
            slug = login_match.group(1)
            resolved_id = resolve_app_id(slug)
            if resolved_id == integration_id:
                matching_statuses.append((_status_order_key(status, idx), status))
            elif resolved_id is None:
                unknown_by_slug.setdefault(slug, []).append((_status_order_key(status, idx), status))
        for entries in unknown_by_slug.values():
            entries.sort(key=lambda pair: pair[0], reverse=True)
            if str(entries[0][1].get("state") or "").lower() != "success":
                return False
        if matching_statuses:
            saw_source = True
            matching_statuses.sort(key=lambda pair: pair[0], reverse=True)
            if str(matching_statuses[0][1].get("state") or "").lower() != "success":
                return False
    return saw_source


def evaluate_ci_rollup(
    rollup: object,
    required_checks: list[str | dict[str, object]],
    *,
    check_runs: list[dict[str, object]] | None = None,
    commit_statuses: list[dict[str, object]] | None = None,
    head_sha: str | None = None,
    resolve_app_id: Callable[[str], int | None] | None = None,
) -> tuple[bool, str]:
    states, failing, pending = _parse_rollup_status(rollup)
    if failing:
        return False, f"failing checks: {', '.join(failing)}"
    if pending:
        return False, f"pending checks: {', '.join(pending)}"
    eval_app_ids: dict[str, int | None] = {}

    def _cached_resolve(slug: str) -> int | None:
        if slug not in eval_app_ids:
            eval_app_ids[slug] = resolve_app_id(slug) if resolve_app_id is not None else None
        return eval_app_ids[slug]

    cached_resolver = _cached_resolve if resolve_app_id is not None else None
    missing: list[str] = []
    for req in required_checks:
        if isinstance(req, str):
            ctx, integ = req.strip(), None
        else:
            ctx = str(req.get("context") or "").strip()
            raw_integ = req.get("integration_id")
            integ = raw_integ if isinstance(raw_integ, int) and not isinstance(raw_integ, bool) else None
        if not ctx:
            continue
        ok = (
            states.get(ctx) == "SUCCESS"
            if integ is None
            else _source_bound_check_ok(
                ctx,
                integ,
                check_runs=check_runs,
                commit_statuses=commit_statuses,
                head_sha=head_sha,
                resolve_app_id=cached_resolver,
            )
        )
        if not ok:
            missing.append(ctx)
    if missing:
        return False, f"missing required checks: {', '.join(missing)}"
    if not required_checks and not states:
        return False, "no CI checks reported"
    return True, "green"


def _revision_dispatch_state(comments: list[dict[str, object]], head_sha: str) -> tuple[int, bool]:
    total = 0
    for_head = False
    for comment in comments:
        if not is_trusted_marker_author(comment):
            continue
        body = str(comment.get("body") or "").lstrip()
        match = REVISION_MARKER_RE.fullmatch(body.splitlines()[0].strip() if body else "")
        if match:
            total += 1
            if match.group(1) == head_sha:
                for_head = True
    return total, for_head


def fetch_project_snapshot(forge: Forge, owner: str, project_number: int) -> dict[str, object]:
    """Query ProjectV2 metadata and paginated items (up to 1000), failing closed on truncation."""
    cursor: str | None = None
    all_nodes: list[dict[str, object]] = []
    project_id = field_id = ""
    option_map: dict[str, str] = {}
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
        pid, status_field, items = project.get("id"), project.get("field"), project.get("items")
        if not isinstance(pid, str) or not isinstance(status_field, dict) or not isinstance(items, dict):
            raise ValueError(f"project #{project_number} payload is malformed")
        fid, options = status_field.get("id"), status_field.get("options")
        if not isinstance(fid, str) or not isinstance(options, list):
            raise ValueError(f"project #{project_number} Status field is malformed")
        project_id, field_id = pid, fid
        option_map = {str(o["name"]): str(o["id"]) for o in options if isinstance(o, dict) and isinstance(o.get("name"), str) and isinstance(o.get("id"), str)}
        page_info, nodes, tc = items.get("pageInfo"), items.get("nodes"), items.get("totalCount")
        if not isinstance(page_info, dict) or not isinstance(nodes, list) or not isinstance(tc, int):
            raise ValueError(f"project #{project_number} items connection is malformed")
        all_nodes.extend(n for n in nodes if isinstance(n, dict))
        has_next = page_info.get("hasNextPage")
        if has_next is False:
            if tc > len(all_nodes):
                raise ValueError(f"project #{project_number} items readback is truncated ({len(all_nodes)}/{tc})")
            return {"project_id": project_id, "status_field_id": field_id, "options": option_map, "items": all_nodes}
        end_cursor = page_info.get("endCursor")
        if has_next is not True or not isinstance(end_cursor, str) or not end_cursor or end_cursor == cursor:
            raise ValueError(f"project #{project_number} items cursor is missing or stalled")
        cursor = end_cursor
    raise ValueError(f"project #{project_number} items readback is truncated (hasNextPage=true past {MAX_PROJECT_PAGES * 100})")


def validate_project_done_option(snap: dict[str, object], project_number: int) -> str:
    done_option = snap["options"].get("Done")  # type: ignore[union-attr]
    if not isinstance(done_option, str) or not done_option:
        raise ValueError(f"project #{project_number} has no Done status option")
    return done_option


def discover_in_review_prs(forge: Forge, repository: str, owner: str, project_number: int) -> list[int]:
    """Return sorted same-repo PR numbers for OPEN/MERGED PRs or issues still in 'In Review'."""
    snap = fetch_project_snapshot(forge, owner, project_number)
    repo_key = repository.casefold()
    pr_numbers: set[int] = set()
    open_issues: set[int] = set()
    for node in snap["items"]:  # type: ignore[union-attr]
        if not isinstance(node, dict):
            continue
        fv = node.get("fieldValueByName")
        if not isinstance(fv, dict) or fv.get("name") != "In Review":
            continue
        content = node.get("content")
        if not isinstance(content, dict):
            continue
        crepo = content.get("repository")
        full = str(crepo.get("nameWithOwner") or "").casefold() if isinstance(crepo, dict) else ""
        if full != repo_key:
            continue
        typ, num = content.get("__typename"), content.get("number")
        if not isinstance(num, int) or num < 1:
            continue
        if typ == "PullRequest":
            if content.get("state") in ("OPEN", "MERGED") and content.get("isDraft") is False and content.get("isCrossRepository") is False:
                pr_numbers.add(num)
        elif typ == "Issue":
            if content.get("state") == "OPEN":
                open_issues.add(num)
            elif content.get("state") == "CLOSED":
                closed_by = (content.get("closedByPullRequestsReferences") or {}).get("nodes") or []
                for ref in closed_by:
                    if (
                        _ref_matches_repo(ref, repository)
                        and ref.get("state") == "MERGED"
                        and ref.get("isCrossRepository") is False
                    ):
                        pr_numbers.add(int(ref["number"]))
    if open_issues:
        open_prs = forge.read(
            "pr", "list", "--repo", repository, "--state", "open", "--limit", "100",
            "--json", "number,isDraft,isCrossRepository,closingIssuesReferences",
        )
        if not isinstance(open_prs, list) or len(open_prs) >= 100:
            raise ValueError("open PR readback exceeds its bound while matching In Review issues")
        for pr in open_prs:
            if not isinstance(pr, dict) or pr.get("isDraft") is True or pr.get("isCrossRepository") is True:
                continue
            for ref in pr.get("closingIssuesReferences") or []:
                if _ref_matches_repo(ref, repository) and ref.get("number") in open_issues:
                    pnum = pr.get("number")
                    if isinstance(pnum, int) and pnum > 0:
                        pr_numbers.add(pnum)
    return sorted(pr_numbers)


def sync_project_done(
    forge: Forge, repository: str, owner: str, project_number: int, pr_number: int, closing_issues: list[int],
    *, require_closed_issues: bool = False,
) -> list[str]:
    """Set Project Status = Done on PR and linked closing issue(s), skipping items already Done."""
    snap = fetch_project_snapshot(forge, owner, project_number)
    done_option = validate_project_done_option(snap, project_number)
    repo_key = repository.casefold()
    issue_set = {num for num in closing_issues if isinstance(num, int) and num > 0}
    targets: list[tuple[str, str, str]] = []
    for node in snap["items"]:  # type: ignore[union-attr]
        if not isinstance(node, dict):
            continue
        item_id, content = node.get("id"), node.get("content")
        if not isinstance(item_id, str) or not isinstance(content, dict):
            continue
        crepo = content.get("repository")
        full = str(crepo.get("nameWithOwner") or "").casefold() if isinstance(crepo, dict) else ""
        if full != repo_key:
            continue
        typ, num = content.get("__typename"), content.get("number")
        fv = node.get("fieldValueByName")
        status_now = str(fv.get("name") or "") if isinstance(fv, dict) else ""
        if typ == "PullRequest" and num == pr_number:
            targets.append((item_id, f"PR #{num}", status_now))
        elif typ == "Issue" and num in issue_set:
            if require_closed_issues and content.get("state") != "CLOSED":
                continue
            targets.append((item_id, f"Issue #{num}", status_now))
    if not targets:
        return []
    pending = [(iid, label) for iid, label, st in targets if st != "Done"]
    for item_id, _label in pending:
        forge.read(
            "api", "graphql", "-f", f"query={UPDATE_PROJECT_STATUS_MUTATION}",
            "-f", f"projectId={snap['project_id']}", "-f", f"itemId={item_id}",
            "-f", f"fieldId={snap['status_field_id']}", "-f", f"optionId={done_option}",
        )
    if not pending:
        return []
    verified = fetch_project_snapshot(forge, owner, project_number)
    statuses = {
        node["id"]: str((node.get("fieldValueByName") or {}).get("name") or "")
        for node in verified["items"]  # type: ignore[union-attr]
        if isinstance(node, dict) and isinstance(node.get("id"), str) and isinstance(node.get("fieldValueByName"), dict)
    }
    synced: list[str] = []
    for item_id, label, _st in targets:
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
    worktree_root: Path | None, *, pr_number: int | None = None, run_fn: RunFn | None = None
) -> tuple[list[str], list[str]]:
    """Safely remove only PR-owned non-symlink directories carrying .crust-in-review-pr."""
    if worktree_root is None or pr_number is None or not worktree_root.exists():
        return [], []
    if worktree_root.is_symlink() or not worktree_root.is_dir():
        return [], [f"refused non-directory or symlink worktree_root: {worktree_root}"]
    runner, removed, warnings = run_fn or _run_cmd, [], []
    for child in sorted(worktree_root.iterdir()):
        if child.is_symlink():
            warnings.append(f"skipped symlink worktree entry: {child}")
            continue
        if not child.is_dir() or not _is_owned_pr_dir(child, pr_number):
            continue
        try:
            marker = child / ".crust-in-review-pr"
            if (child / ".git").exists():
                resolved_child = child.resolve()
                marker_text = marker.read_text(encoding="utf-8")
                marker.unlink()
                code, out = runner(["git", "-C", str(ROOT), "worktree", "remove", str(resolved_child)], timeout=30)
                if code != 0:
                    marker.write_text(marker_text, encoding="utf-8")
                    warnings.append(f"failed to remove git worktree {child}: {out.strip()}")
                    continue
                removed.append(str(resolved_child))
            else:
                shutil.rmtree(child)
                removed.append(str(child))
        except OSError as exc:
            warnings.append(f"failed to remove {child}: {exc}")
    return removed, warnings


def _run_cleanup(
    *, no_cleanup: bool, worktree_root: Path | None, pr_number: int | None, run_fn: RunFn | None = None
) -> dict[str, object]:
    if no_cleanup:
        return {"worktrees_removed": [], "volumes_removed": [], "warnings": []}
    wt_removed, warnings = cleanup_owned_worktrees(worktree_root, pr_number=pr_number, run_fn=run_fn)
    vol_removed: list[str] = []
    try:
        removed, failed = remove_orphaned_volumes(os.environ.get("FACTORY_DOCKER_BIN", "docker"))
        vol_removed.extend(removed)
        warnings.extend(f"failed to remove orphaned Docker volume: {name}" for name in failed)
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
        forge: Forge | None = None, run_fn: RunFn | None = None,
    ) -> None:
        self.owner_repo_owner, self.repo_name = validate_repo(repository)
        self.repository, self.owner = f"{self.owner_repo_owner}/{self.repo_name}", owner or self.owner_repo_owner
        self.project_number, self.actor, self.dry_run, self.no_merge = project_number, actor, dry_run, no_merge
        self.require_lean_review, self.max_revisions, self.no_cleanup = require_lean_review, max_revisions, no_cleanup
        self.worktree_root, self.revision_cmd = worktree_root, revision_cmd
        self.forge = forge if forge is not None else Forge(self.repository)
        self.run_fn: RunFn = run_fn if run_fn is not None else _run_cmd
        self._ancestor_cache: dict[tuple[str, str], bool] = {}
        self._app_id_cache: dict[str, int | None] = {}

    def verify_maintainer_authority(self) -> str:
        code, output = self.run_fn([self.forge.binary, "api", "user", "--jq", ".login"], timeout=30)
        resolved = output.strip()
        if code != 0 or not resolved:
            raise ValueError("cannot resolve acting GitHub login; refusing to mutate")
        if self.actor and resolved != self.actor:
            raise ValueError(f"acting token login '{resolved}' does not match requested --actor '{self.actor}'")
        if not has_write_permission(self.forge, resolved):
            raise ValueError(f"actor '{resolved}' lacks maintainer write permission on {self.repository}")
        return resolved

    def _fetch_pr_view(self, pr_number: int) -> dict[str, object]:
        data = self.forge.read("pr", "view", str(pr_number), "--repo", self.repository, "--json", PR_VIEW_FIELDS)
        if not isinstance(data, dict):
            raise ValueError(f"PR #{pr_number} metadata readback is malformed")
        return data

    def _post_comment(self, pr_number: int, body: str) -> None:
        post_pr_comment(self.forge.binary, self.repository, pr_number, body, run_fn=self.run_fn)

    def _run_lean_review(self, pr_number: int) -> tuple[int, str]:
        argv = [str(ROOT / "scripts" / "pr-lean-review"), str(pr_number), "--repo", self.repository]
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
            [self.forge.binary, "pr", "merge", str(pr_number), "--repo", self.repository, "--squash", "--delete-branch", "--match-head-commit", head_sha],
            timeout=60,
        )
        if code != 0:
            raise ValueError(f"failed to squash-merge PR #{pr_number} @ {head_sha[:7]}")

    def _is_trusted_base_ancestor(self, candidate_base: str, current_base: str) -> bool:
        if not SHA_RE.fullmatch(candidate_base) or not SHA_RE.fullmatch(current_base):
            return False
        key = (candidate_base, current_base)
        if key in self._ancestor_cache:
            return self._ancestor_cache[key]
        trusted = False
        try:
            data = self.forge.api(f"compare/{candidate_base}...{current_base}")
            merge_base = data.get("merge_base_commit") if isinstance(data, dict) else None
            trusted = (
                isinstance(data, dict)
                and data.get("status") in ("ahead", "identical")
                and data.get("behind_by") == 0
                and isinstance(merge_base, dict)
                and merge_base.get("sha") == candidate_base
            )
        except (ValueError, RuntimeError, KeyError, TypeError, OSError):
            trusted = False
        self._ancestor_cache[key] = trusted
        return trusted

    def _resolve_app_id(self, slug: str) -> int | None:
        if slug in self._app_id_cache:
            return self._app_id_cache[slug]
        resolved: int | None = None
        try:
            data = self.forge.read("api", f"apps/{slug}")
            if (
                isinstance(data, dict)
                and data.get("slug") == slug
                and isinstance(data.get("id"), int)
                and not isinstance(data.get("id"), bool)
            ):
                resolved = data["id"]
        except (ValueError, RuntimeError, KeyError, TypeError, OSError):
            resolved = None
        if resolved is not None:
            self._app_id_cache[slug] = resolved
        return resolved

    def _fetch_source_bound_ci(
        self, head_sha: str, required_checks: list[dict[str, object]]
    ) -> tuple[list[dict[str, object]] | None, list[dict[str, object]] | None]:
        if not any(isinstance(r.get("integration_id"), int) for r in required_checks):
            return None, None
        return fetch_head_check_runs(self.forge, head_sha), fetch_head_commit_statuses(self.forge, head_sha)

    def _evaluate_review_evidence(self, pr_number: int, head_sha: str, base_sha: str, comments: list[dict[str, object]], *, is_dependabot: bool) -> tuple[str, object, bool]:
        """Return (droid_status, droid_state, fallback_clean) using authenticated workflow provenance."""
        droid_state = None
        droid_status = "missing"
        try:
            _rid, droid_state, resolved = completed_review_details(
                self.forge, comments, head_sha, pr_number, "main", base_sha,
                require_resolved=False, is_trusted_ancestor=self._is_trusted_base_ancestor,
            )
            droid_status = "clean" if resolved else "findings"
        except ReviewEvidencePending:
            droid_status = "pending"
        except ReviewEvidenceMissing:
            droid_status = "missing"
        except ReviewEvidenceFailed:
            droid_status = "failed"
        if is_dependabot and droid_status == "missing":
            droid_status, droid_state = completed_tagged_dependabot_review(self.forge, comments, head_sha, "main")
        fallback_clean = completed_claude_fallback_review(
            self.forge, comments, head_sha, pr_number, "main", base_sha,
            is_trusted_ancestor=self._is_trusted_base_ancestor,
        )
        return droid_status, droid_state, fallback_clean

    def process_pr(self, pr_number: int) -> dict[str, object]:
        with pr_lock("crust-in-review", self.repository, str(pr_number)):
            return self._process_pr_locked(pr_number)

    def _process_pr_locked(self, pr_number: int) -> dict[str, object]:
        result: dict[str, object] = {"pr": pr_number, "repository": self.repository, "action": "unknown"}
        pr = self._fetch_pr_view(pr_number)
        if pr.get("state") == "MERGED":
            if not self.dry_run and not FACTORY_DELIVERY_MARKER_RE.search(str(pr.get("body") or "")):
                try:
                    synced = sync_project_done(
                        self.forge, self.repository, self.owner, self.project_number, pr_number,
                        _closing_issue_numbers(pr, self.repository), require_closed_issues=True,
                    )
                    if synced:
                        result["action"], result["project_synced"] = "merged_synced", synced
                        return result
                except (ValueError, RuntimeError, KeyError, TypeError, OSError) as exc:
                    result["action"], result["project_sync_error"] = "error", str(exc)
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
        head_sha, base_sha = str(pr.get("headRefOid") or ""), str(pr.get("baseRefOid") or "")
        if not SHA_RE.fullmatch(head_sha) or not SHA_RE.fullmatch(base_sha):
            raise ValueError(f"PR #{pr_number} has invalid head/base SHA")
        result["head_sha"], result["base_sha"] = head_sha, base_sha
        if FACTORY_DELIVERY_MARKER_RE.search(str(pr.get("body") or "")):
            result["action"] = "delegated_factory"
            return result

        comments = self.forge.fetch_issue_comments(pr_number)
        is_dependabot = is_dependabot_author(pr.get("author"))
        result["dependabot"] = is_dependabot
        mergeable, merge_state = str(pr.get("mergeable") or "").upper(), str(pr.get("mergeStateStatus") or "").upper()
        if mergeable == "CONFLICTING" or merge_state == "DIRTY":
            if is_dependabot:
                requested_pair, total_rebases = dependabot_rebase_state(comments, head_sha, base_sha)
                if requested_pair:
                    result["action"] = "waiting_rebase"
                    return result
                if total_rebases >= MAX_DEPENDABOT_REBASES:
                    result["action"], result["reason"] = "conflict_blocked", f"reached Dependabot rebase cap ({MAX_DEPENDABOT_REBASES})"
                    return result
                if not self.dry_run:
                    self._post_comment(pr_number, format_dependabot_rebase_comment(head_sha, base_sha))
                result["action"] = "rebase_requested"
                return result
            if has_conflict_notice(comments, head_sha):
                result["action"] = "conflict_pending"
                return result
            if not self.dry_run:
                self._post_comment(pr_number, format_conflict_notice_comment(head_sha, base_sha))
            result["action"] = "conflict_flagged"
            return result

        exact_lean = latest_lean_and_addressed(comments, head_sha, base_sha)[0]
        if exact_lean is None:
            if self.dry_run:
                result["would_run_lean_review"] = True
            else:
                code, _out = self._run_lean_review(pr_number)
                if code != 0:
                    result["action"], result["reason"] = "lean_review_error", f"pr-lean-review exited {code}"
                    return result
                comments = self.forge.fetch_issue_comments(pr_number)
                exact_lean = latest_lean_and_addressed(comments, head_sha, base_sha)[0]

        required_checks = _extract_required_checks(self.forge.main_rules())
        head_check_runs, head_statuses = self._fetch_source_bound_ci(head_sha, required_checks)
        ci_green, ci_detail = evaluate_ci_rollup(
            pr.get("statusCheckRollup"),
            required_checks,
            check_runs=head_check_runs,
            commit_statuses=head_statuses,
            head_sha=head_sha,
            resolve_app_id=self._resolve_app_id,
        )
        result["ci"] = ci_detail
        droid_status, droid_state, fallback_clean = self._evaluate_review_evidence(
            pr_number, head_sha, base_sha, comments, is_dependabot=is_dependabot
        )
        result["droid_review"], result["claude_fallback_clean"] = droid_status, fallback_clean

        if is_dependabot and ci_green and droid_status == "missing" and not fallback_clean:
            fresh_pr = self._fetch_pr_view(pr_number)
            fresh_comments = self.forge.fetch_issue_comments(pr_number)
            fresh_runs, fresh_statuses = self._fetch_source_bound_ci(head_sha, required_checks)
            fresh_ci, _ = evaluate_ci_rollup(
                fresh_pr.get("statusCheckRollup"),
                required_checks,
                check_runs=fresh_runs,
                commit_statuses=fresh_statuses,
                head_sha=head_sha,
                resolve_app_id=self._resolve_app_id,
            )
            if (
                fresh_pr.get("state") != "OPEN"
                or fresh_pr.get("headRefOid") != head_sha
                or fresh_pr.get("baseRefOid") != base_sha
                or not fresh_ci
            ):
                result["action"] = "toctou_drift" if fresh_ci else "waiting_ci"
                return result
            if has_dependabot_review_trigger(fresh_comments, head_sha):
                result["action"] = "waiting_review"
                return result
            if not self.dry_run:
                self._post_comment(pr_number, format_dependabot_review_comment(head_sha))
            result["action"] = "review_triggered"
            return result

        pr_data, threads = fetch_pr_threads(self.forge, pr_number)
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
            result["unresolved_threads"], result["changes_requested"], result["findings_count"] = len(unresolved), changes_requested, len(actionable)
            if self.revision_cmd and actionable:
                live_rev_pr = self._fetch_pr_view(pr_number)
                live_rev_comments = self.forge.fetch_issue_comments(pr_number)
                if (
                    live_rev_pr.get("state") != "OPEN"
                    or live_rev_pr.get("baseRefName") != "main"
                    or live_rev_pr.get("headRefOid") != head_sha
                    or live_rev_pr.get("baseRefOid") != base_sha
                ):
                    result["action"] = "toctou_drift"
                    return result
                live_rev_droid, live_rev_state, _ = self._evaluate_review_evidence(
                    pr_number, head_sha, base_sha, live_rev_comments, is_dependabot=is_dependabot
                )
                live_rev_lean = unaddressed_lean_review(live_rev_comments, head_sha, base_sha)
                live_actionable: list[str] = []
                if live_rev_droid == "findings" and live_rev_state is not None:
                    live_actionable.extend(open_review_findings(live_rev_state))
                if live_rev_lean:
                    live_actionable.extend(extract_lean_review_findings(live_rev_comments, head_sha, base_sha))
                if not live_actionable:
                    result["action"] = "toctou_drift"
                    return result
                actionable = live_actionable
                dispatched, dispatched_head = _revision_dispatch_state(live_rev_comments, head_sha)
                if dispatched_head:
                    result["action"] = "revision_pending"
                    return result
                if dispatched >= self.max_revisions:
                    result["action"] = "revision_budget_exhausted"
                    return result
                if not self.dry_run:
                    # Reserve attempt before dispatch so crashes/API errors never bypass max_revisions.
                    self._post_comment(pr_number, f"<!-- crust-in-review-revision:v1 head={head_sha} -->\nDispatching bounded review revision attempt {dispatched + 1}/{self.max_revisions}.")
                    code, _out = self._dispatch_revision(pr_number, head_sha, base_sha, actionable)
                    if code != 0:
                        result["action"] = "revision_error"
                        return result
                result["action"] = "revision_dispatched"
                return result
            result["action"] = "findings_pending"
            return result

        if not ci_green:
            result["action"] = "waiting_ci"
            return result
        if droid_status == "failed" and not fallback_clean:
            raise ValueError("current-head Droid review failed operationally without a clean Claude fallback")
        if droid_status == "pending" or (droid_status != "clean" and not fallback_clean):
            result["action"] = "waiting_review"
            return result
        if self.require_lean_review and exact_lean is None:
            result["action"] = "waiting_lean_review"
            return result
        if merge_state not in ("CLEAN", "HAS_HOOKS") or mergeable != "MERGEABLE":
            result["action"], result["reason"] = "not_mergeable", f"mergeable={mergeable}, mergeStateStatus={merge_state}"
            return result
        if self.dry_run or self.no_merge:
            result["action"] = "ready_to_merge"
            return result

        # Validate live project Done option before the final reviewer-state read on every merge.
        validate_project_done_option(
            fetch_project_snapshot(self.forge, self.owner, self.project_number), self.project_number
        )

        # Pre-merge live TOCTOU re-check: verify provenance first, then re-read threads/decision last
        # so late reviewer vetoes arriving during comment or Actions lookups still block merging.
        live_pr = self._fetch_pr_view(pr_number)
        live_comments = self.forge.fetch_issue_comments(pr_number)
        live_runs, live_statuses = self._fetch_source_bound_ci(head_sha, required_checks)
        live_ci_green, _ = evaluate_ci_rollup(
            live_pr.get("statusCheckRollup"),
            required_checks,
            check_runs=live_runs,
            commit_statuses=live_statuses,
            head_sha=head_sha,
            resolve_app_id=self._resolve_app_id,
        )
        live_droid, _live_state, live_fallback = self._evaluate_review_evidence(
            pr_number, head_sha, base_sha, live_comments, is_dependabot=is_dependabot
        )
        live_exact_lean = latest_lean_and_addressed(live_comments, head_sha, base_sha)[0]
        live_data, live_threads = fetch_pr_threads(self.forge, pr_number)
        live_unresolved = [t for t in live_threads if isinstance(t, dict) and t.get("isResolved") is not True]
        if (
            live_pr.get("state") != "OPEN" or live_data.get("state") != "OPEN"
            or live_pr.get("isDraft") is not False or live_data.get("isDraft") is not False
            or live_pr.get("isCrossRepository") is not False
            or live_pr.get("baseRefName") != "main" or live_data.get("baseRefName") != "main"
            or live_pr.get("headRefOid") != head_sha or live_data.get("headRefOid") != head_sha
            or live_pr.get("baseRefOid") != base_sha or live_data.get("baseRefOid") != base_sha
            or FACTORY_DELIVERY_MARKER_RE.search(str(live_pr.get("body") or ""))
            or str(live_pr.get("mergeable") or "").upper() != "MERGEABLE"
            or str(live_pr.get("mergeStateStatus") or "").upper() not in ("CLEAN", "HAS_HOOKS")
            or not live_ci_green
            or live_droid in ("findings", "pending")
            or (live_droid != "clean" and not live_fallback)
            or (self.require_lean_review and live_exact_lean is None)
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
            result["project_synced"], result["project_sync_error"] = [], str(exc)
        result["cleanup"] = _run_cleanup(
            no_cleanup=self.no_cleanup, worktree_root=self.worktree_root, pr_number=pr_number, run_fn=self.run_fn
        )
        return result


def parse_args(argv: list[str]) -> argparse.Namespace:
    p = argparse.ArgumentParser(description="Automate In Review PR processing.")
    p.add_argument("prs", nargs="*", help="PR number(s)")
    p.add_argument("--all", action="store_true", help="Discover all In Review PRs")
    p.add_argument("--repo", default=default_repo())
    p.add_argument("--owner", help="ProjectV2 owner login")
    p.add_argument("--project", type=int, default=DEFAULT_PROJECT_NUMBER)
    p.add_argument("--actor", help="Explicit GitHub login to match token")
    p.add_argument("--dry-run", action="store_true")
    p.add_argument("--no-merge", action="store_true")
    p.add_argument("--require-lean-review", action="store_true")
    p.add_argument("--max-revisions", type=int, default=DEFAULT_MAX_REVISIONS)
    p.add_argument("--no-cleanup", action="store_true")
    p.add_argument("--worktree-root", type=Path)
    p.add_argument("--revision-cmd", help="Bounded revision command (JSON stdin)")
    p.add_argument("--json", action="store_true", dest="as_json")
    return p.parse_args(argv)


def format_results(results: list[dict[str, object]]) -> str:
    if not results:
        return "process-in-review: no matching In Review PRs"
    return "\n".join(
        f"process-in-review: PR #{item['pr']}"
        + (f" @ {str(item['head_sha'])[:7]}" if item.get("head_sha") else "")
        + f" -> {item['action']}"
        + (f" ({item['reason']})" if item.get("reason") else "")
        for item in results
    )


def main(argv: list[str]) -> int:
    install_termination_handlers()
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
            snap = fetch_project_snapshot(processor.forge, processor.owner, processor.project_number)
            validate_project_done_option(snap, processor.project_number)
        if args.all:
            discovered = discover_in_review_prs(processor.forge, processor.repository, processor.owner, processor.project_number)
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

    print(json.dumps({"repository": repo, "results": results}, indent=2) if args.as_json else format_results(results))
    error_actions = {"lean_review_error", "revision_error", "conflict_blocked", "error"}
    return 1 if any(r.get("action") in error_actions or bool(r.get("project_sync_error")) for r in results) else 0
