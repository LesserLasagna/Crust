"""Offline unit tests for automated In Review PR processing and provenance checks."""

from __future__ import annotations

import json
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import factorylib.in_review as in_review_mod  # noqa: E402
from factorylib.forge import (  # noqa: E402
    ReviewEvidenceMissing,
    ReviewEvidencePending,
    completed_claude_fallback_review,
    completed_tagged_dependabot_review,
)
from factorylib.in_review import (  # noqa: E402
    InReviewProcessor,
    cleanup_owned_worktrees,
    discover_in_review_prs,
    evaluate_ci_rollup,
    fetch_project_snapshot,
    main as in_review_main,
    sync_project_done,
)
from factorylib.pr_review import (  # noqa: E402
    format_conflict_notice_comment,
    format_dependabot_rebase_comment,
    format_dependabot_review_comment,
)

HEAD_A, BASE_A, BASE_B = "a" * 40, "b" * 40, "c" * 40
REPO = "LesserLasagna/Crust"
REPO_REF = {"owner": {"login": "LesserLasagna"}, "name": "Crust"}


def _trusted(body: str, *, assoc: str = "OWNER", login: str = "LesserLasagna") -> dict[str, object]:
    return {"author_association": assoc, "body": body, "user": {"login": login}, "html_url": "https://example.test/c"}


def _lean(head: str = HEAD_A, base: str = BASE_A, status: str = "clean", extra: str = "") -> dict[str, object]:
    body = f"<!-- crust-lean-review:v1 head={head} base={base} status={status} -->"
    return _trusted(f"{body}\n{extra}" if extra else body)


def _fallback(head: str = HEAD_A, status: str = "clean") -> dict[str, object]:
    verdict = "CLEAN" if status == "clean" else "FINDINGS"
    blocking = "None." if status == "clean" else "- Bug found"
    body = (
        f"<!-- crust-claude-fallback:v1 head={head} status={status} -->\n"
        f"### Standards\nOK.\n### Spec\nOK.\n### Blocking Findings\n{blocking}\nVerdict: {verdict}"
    )
    return {"author_association": "NONE", "user": {"login": "github-actions[bot]"}, "body": body}


def _proj_item(item_id: str, status: str, typ: str, number: int, *, repo: str = REPO, state: str = "OPEN", draft: bool = False, cross: bool = False, closed_by=()) -> dict[str, object]:
    content: dict[str, object] = {"__typename": typ, "number": number, "state": state, "repository": {"nameWithOwner": repo}}
    if typ == "PullRequest":
        content.update({"isDraft": draft, "isCrossRepository": cross})
    else:
        content["closedByPullRequestsReferences"] = {"nodes": list(closed_by)}
    return {"id": item_id, "fieldValueByName": {"name": status}, "content": content}


def _project_payload(nodes: list[dict[str, object]], *, has_next: bool = False, end_cursor: str | None = None, total_count: int | None = None) -> dict[str, object]:
    return {"data": {"user": {"projectV2": {
        "id": "PVT_1",
        "field": {"id": "PVTSSF_1", "options": [{"id": "opt_review", "name": "In Review"}, {"id": "opt_done", "name": "Done"}]},
        "items": {"totalCount": len(nodes) if total_count is None else total_count, "pageInfo": {"hasNextPage": has_next, "endCursor": end_cursor}, "nodes": nodes},
    }}}}


def _pr_view(*, state="OPEN", is_draft=False, head=HEAD_A, base=BASE_A, base_ref="main", mergeable="MERGEABLE", merge_state="CLEAN", author=None, body="Closes #10", closing=None, rollup=None) -> dict[str, object]:
    return {
        "number": 42, "state": state, "isDraft": is_draft, "headRefOid": head,
        "baseRefName": base_ref, "baseRefOid": base, "mergeable": mergeable,
        "mergeStateStatus": merge_state, "reviewDecision": None, "isCrossRepository": False,
        "author": author if author is not None else {"__typename": "User", "login": "LesserLasagna"},
        "body": body, "closingIssuesReferences": closing if closing is not None else [{"number": 10, "repository": REPO_REF}],
        "statusCheckRollup": rollup if rollup is not None else [{"__typename": "CheckRun", "name": "gate", "status": "COMPLETED", "conclusion": "SUCCESS"}],
    }


def _threads_payload(*, state="OPEN", is_draft=False, head=HEAD_A, base=BASE_A, base_ref="main", unresolved=0, decision=None) -> dict[str, object]:
    nodes = [{"id": f"T{i}", "isResolved": i >= unresolved, "path": "a.py", "line": i + 1} for i in range(max(unresolved, 1))]
    if unresolved == 0:
        nodes = [{"id": "T0", "isResolved": True, "path": "a.py", "line": 1}]
    return {"data": {"repository": {"pullRequest": {
        "state": state, "isDraft": is_draft, "baseRefName": base_ref, "headRefOid": head,
        "baseRefOid": base, "reviewDecision": decision,
        "reviewThreads": {"pageInfo": {"hasNextPage": False}, "nodes": nodes},
    }}}}


class FakeForge:
    repository = REPO
    binary = "gh"

    def __init__(self, *, pr_views=None, threads=None, comments=None, rules=None, project_snapshots=None, open_prs=None, permission="admin", api_map=None, files=None) -> None:
        self.pr_views = list(pr_views or [_pr_view()])
        self.threads = list(threads or [_threads_payload()])
        self.comments = list(comments or [[]])
        self.rules = rules if rules is not None else [{"type": "required_status_checks", "parameters": {"required_status_checks": [{"context": "gate"}]}}]
        self.project_snapshots = list(project_snapshots or [_project_payload([])])
        self.open_prs = list(open_prs or [])
        self.permission = permission
        self.api_map = dict(api_map or {})
        self.files = dict(files or {})
        self.mutations: list[tuple[str, ...]] = []
        self._idx = {"pr": 0, "th": 0, "c": 0, "proj": 0}

    def _take(self, key: str, items: list):
        i = self._idx[key]
        if i < len(items) - 1:
            self._idx[key] = i + 1
        return items[min(i, len(items) - 1)]

    def read(self, *args: str):
        if args[:2] == ("pr", "view"):
            return self._take("pr", self.pr_views)
        if args[:2] == ("pr", "list"):
            return self.open_prs
        if args[:2] == ("api", "graphql"):
            joined = " ".join(args)
            if "updateProjectV2ItemFieldValue" in joined:
                self.mutations.append(args)
                return {"data": {"updateProjectV2ItemFieldValue": {"projectV2Item": {"id": "ok"}}}}
            return self._take("proj", self.project_snapshots) if "projectV2" in joined else self._take("th", self.threads)
        raise AssertionError(f"unexpected forge.read: {args}")

    def api(self, suffix: str):
        if suffix in self.api_map:
            return self.api_map[suffix]
        base = suffix.split("?", 1)[0]
        if base in self.api_map:
            return self.api_map[base]
        if "collaborators/" in suffix:
            return {"permission": self.permission}
        if "actions/workflows/" in suffix:
            return {"workflow_runs": [], "total_count": 0}
        return {}

    def read_paginated(self, path: str):
        return self.api_map.get(path, [])

    def file(self, path: str, ref: str = "main"):
        return self.files.get((path, ref), "workflow")

    def fetch_issue_comments(self, _pr: int):
        return list(self._take("c", self.comments))

    def main_rules(self):
        return self.rules


class InReviewProjectTests(unittest.TestCase):
    def test_fetch_project_snapshot_paginates_and_fails_closed(self):
        p1 = _project_payload([_proj_item("i1", "In Review", "PullRequest", 1)], has_next=True, end_cursor="c1", total_count=2)
        p2 = _project_payload([_proj_item("i2", "Done", "PullRequest", 2)], has_next=False, total_count=2)
        self.assertEqual(len(fetch_project_snapshot(FakeForge(project_snapshots=[p1, p2]), "LesserLasagna", 4)["items"]), 2)
        with self.assertRaisesRegex(ValueError, "cursor"):
            fetch_project_snapshot(FakeForge(project_snapshots=[_project_payload([], has_next=True)]), "LesserLasagna", 4)
        with self.assertRaisesRegex(ValueError, "0/5"):
            fetch_project_snapshot(FakeForge(project_snapshots=[_project_payload([], total_count=5)]), "LesserLasagna", 4)

    def test_discover_in_review_prs_handles_open_merged_and_partial_closed_issues(self):
        closed_by = [{"number": 44, "state": "MERGED", "isCrossRepository": False, "repository": {"nameWithOwner": REPO}}]
        nodes = [
            _proj_item("item_pr", "In Review", "PullRequest", 42),
            _proj_item("item_merged", "In Review", "PullRequest", 43, state="MERGED"),
            _proj_item("item_closed_issue", "In Review", "Issue", 11, state="CLOSED", closed_by=closed_by),
            _proj_item("item_fork", "In Review", "PullRequest", 88, cross=True),
            _proj_item("item_issue", "In Review", "Issue", 10),
            _proj_item("item_draft", "In Review", "PullRequest", 99, draft=True),
            _proj_item("item_other", "In Review", "PullRequest", 77, repo="Other/Repo"),
        ]
        open_prs = [
            {"number": 55, "isDraft": False, "isCrossRepository": False, "closingIssuesReferences": [{"number": 10, "repository": REPO_REF}]},
            {"number": 77, "isDraft": False, "isCrossRepository": False, "closingIssuesReferences": [{"number": 10, "repository": {"owner": {"login": "Other"}, "name": "Repo"}}]},
        ]
        self.assertEqual(discover_in_review_prs(FakeForge(project_snapshots=[_project_payload(nodes)], open_prs=open_prs), REPO, "LesserLasagna", 4), [42, 43, 44, 55])

    def test_sync_project_done_skips_already_done_and_verifies_readback(self):
        before = [_proj_item("item_pr", "Done", "PullRequest", 42), _proj_item("item_issue", "In Review", "Issue", 10)]
        after = [_proj_item("item_pr", "Done", "PullRequest", 42), _proj_item("item_issue", "Done", "Issue", 10)]
        forge = FakeForge(project_snapshots=[_project_payload(before), _project_payload(after)])
        self.assertEqual(sync_project_done(forge, REPO, "LesserLasagna", 4, 42, [10]), ["PR #42", "Issue #10"])
        self.assertEqual(len(forge.mutations), 1)
        forge_bad = FakeForge(project_snapshots=[_project_payload(before), _project_payload(before)])
        with self.assertRaisesRegex(ValueError, "readback failed"):
            sync_project_done(forge_bad, REPO, "LesserLasagna", 4, 42, [10])


class ProvenanceTests(unittest.TestCase):
    def test_fallback_review_requires_trusted_workflow_run(self):
        comments = [_fallback()]
        runs_path = "actions/workflows/droid-review.yml/runs"
        good_run = {
            "id": 101, "run_attempt": 1, "event": "pull_request", "head_sha": HEAD_A,
            "path": ".github/workflows/droid-review.yml", "conclusion": "success",
            "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": BASE_A}}],
        }
        good_jobs = {"jobs": [{"status": "completed", "conclusion": "success", "steps": [{"name": "Run Claude Code Review Fallback", "status": "completed", "conclusion": "success"}]}]}
        # Unauthenticated comment without matching workflow run is rejected (Droid #1)
        self.assertFalse(completed_claude_fallback_review(FakeForge(api_map={runs_path: {"workflow_runs": [], "total_count": 0}}), comments, HEAD_A, 42, "main", BASE_A))
        # Authenticated run + succeeded fallback step passes using real envelope
        forge = FakeForge(api_map={runs_path: {"workflow_runs": [good_run], "total_count": 1}, "actions/runs/101/attempts/1/jobs?per_page=100": good_jobs})
        self.assertTrue(completed_claude_fallback_review(forge, comments, HEAD_A, 42, "main", BASE_A))

    def test_tagged_dependabot_review_authenticates_droid_yml_run(self):
        trig = _trusted(format_dependabot_review_comment(HEAD_A))
        trig["created_at"] = "2027-01-01T00:00:00Z"
        done = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                f"<!-- droid-review-state:v1 {{\"head\":\"{HEAD_A}\",\"findings\":[]}} -->\n"
                f"<!-- droid-review-completed:v1 head={HEAD_A} run=202 attempt=1 -->"
            ),
        }
        runs_path = "actions/workflows/droid.yml/runs"
        run_obj = {"id": 202, "run_attempt": 1, "path": ".github/workflows/droid.yml", "head_branch": "main", "status": "completed", "conclusion": "success", "created_at": "2027-01-01T00:01:00Z"}
        jobs_obj = {"jobs": [{"status": "completed", "conclusion": "success", "steps": [{"name": "Run Droid Exec", "status": "completed", "conclusion": "success"}]}]}
        forge = FakeForge(api_map={runs_path: {"workflow_runs": [run_obj], "total_count": 1}, "actions/runs/202/attempts/1/jobs?per_page=100": jobs_obj})
        self.assertEqual(completed_tagged_dependabot_review(forge, [trig, done], HEAD_A, "main"), ("clean", {"head": HEAD_A, "findings": []}))
        # Superseded attempt returns missing (Droid #7)
        superseded = dict(run_obj, run_attempt=2)
        forge_sup = FakeForge(api_map={runs_path: {"workflow_runs": [superseded], "total_count": 1}, "actions/runs/202/attempts/1/jobs?per_page=100": jobs_obj})
        self.assertEqual(completed_tagged_dependabot_review(forge_sup, [trig, done], HEAD_A, "main")[0], "missing")
        # Empty runs returns missing even if another PR has a pending run (Opus subset2 F1)
        other_pending = {"id": 303, "run_attempt": 1, "path": ".github/workflows/droid.yml", "head_branch": "main", "status": "in_progress", "conclusion": None, "created_at": "2027-01-01T00:02:00Z"}
        forge_other = FakeForge(api_map={runs_path: {"workflow_runs": [other_pending], "total_count": 1}})
        self.assertEqual(completed_tagged_dependabot_review(forge_other, [trig], HEAD_A, "main")[0], "missing")
        # Tagged Dependabot findings preserve state so bounded reviser receives them (Droid #8)
        dep_finding = {"id": "f1", "severity": "P2", "path": "a.py", "line": 1, "title": "Bump fix", "body": "Fix", "state": "open"}
        done_open = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                f"<!-- droid-review-state:v1 {json.dumps({'head': HEAD_A, 'findings': [dep_finding]})} -->\n"
                f"<!-- droid-review-completed:v1 head={HEAD_A} run=202 attempt=1 -->"
            ),
        }
        dep_forge = FakeForge(
            pr_views=[_pr_view(author={"is_bot": True, "login": "app/dependabot"})],
            comments=[[_lean(), trig, done_open]],
            api_map={runs_path: {"workflow_runs": [run_obj], "total_count": 1}, "actions/runs/202/attempts/1/jobs?per_page=100": jobs_obj},
        )
        got = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("m")):
            res = InReviewProcessor(REPO, forge=dep_forge, run_fn=lambda argv, timeout=60, stdin_text=None: (got.append(stdin_text) if argv[0] == "rev" else None, (0, ""))[1], revision_cmd="rev").process_pr(42)
        self.assertEqual(res["action"], "revision_dispatched")
        self.assertIn("Bump fix", json.loads(got[0] or "{}")["findings"][0])


class InReviewProcessorTests(unittest.TestCase):
    def _proc(self, forge: FakeForge, calls: list[list[str]], **kw):
        def fake_run(argv, timeout=60, stdin_text=None):
            calls.append(list(argv))
            return (0, "LesserLasagna\n") if argv[1:3] == ["api", "user"] else (0, "")

        return InReviewProcessor(REPO, forge=forge, run_fn=fake_run, **kw)

    def test_verify_maintainer_authority_and_actor_match(self):
        with self.assertRaisesRegex(ValueError, "lacks maintainer write permission"):
            self._proc(FakeForge(permission="read"), []).verify_maintainer_authority()
        with self.assertRaisesRegex(ValueError, "does not match requested --actor"):
            self._proc(FakeForge(), [], actor="Other").verify_maintainer_authority()

    def test_skips_cross_repo_and_delegates_factory_marker(self):
        fork = _pr_view()
        fork["isCrossRepository"] = True
        self.assertEqual(self._proc(FakeForge(pr_views=[fork]), []).process_pr(42)["action"], "skipped_cross_repo")
        fac = _pr_view(body="<!-- crust-factory-delivery:v1 issue=12 kind=implementation -->")
        self.assertEqual(self._proc(FakeForge(pr_views=[fac]), []).process_pr(42)["action"], "delegated_factory")

    def test_dependabot_conflict_and_green_ci_revalidation(self):
        dep = {"is_bot": True, "login": "app/dependabot"}
        calls: list[list[str]] = []
        self.assertEqual(self._proc(FakeForge(pr_views=[_pr_view(author=dep, mergeable="CONFLICTING", merge_state="DIRTY")]), calls).process_pr(42)["action"], "rebase_requested")
        prior = [_trusted(format_dependabot_rebase_comment(HEAD_A, str(i) * 40)) for i in range(3)]
        self.assertEqual(self._proc(FakeForge(pr_views=[_pr_view(author=dep, mergeable="CONFLICTING", merge_state="DIRTY")], comments=[prior]), []).process_pr(42)["action"], "conflict_blocked")
        # Stale head before Dependabot @droid review trigger aborts (Droid #8)
        calls_d: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("m")):
            self.assertEqual(self._proc(FakeForge(pr_views=[_pr_view(author=dep), _pr_view(author=dep, head=BASE_B)], comments=[[_lean()]]), calls_d).process_pr(42)["action"], "toctou_drift")
        self.assertEqual(calls_d, [])
        # Fresh green Dependabot PR triggers @droid review
        calls_ok: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("m")):
            self.assertEqual(self._proc(FakeForge(pr_views=[_pr_view(author=dep), _pr_view(author=dep)], comments=[[_lean()]]), calls_ok).process_pr(42)["action"], "review_triggered")
        self.assertTrue(any(c[1:3] == ["pr", "comment"] for c in calls_ok))
        # Spoofed User login does not trigger
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("m")):
            self.assertEqual(self._proc(FakeForge(pr_views=[_pr_view(author={"__typename": "User", "login": "dependabot[bot]"})], comments=[[_lean()]]), []).process_pr(42)["action"], "waiting_review")

    def test_merges_clean_pr_and_blocks_retarget_or_missing_required_lean(self):
        before = [_proj_item("item_pr", "In Review", "PullRequest", 42), _proj_item("item_issue", "In Review", "Issue", 10)]
        after = [_proj_item("item_pr", "Done", "PullRequest", 42), _proj_item("item_issue", "Done", "Issue", 10)]
        forge = FakeForge(pr_views=[_pr_view(), _pr_view()], comments=[[_lean(), _fallback()]], project_snapshots=[_project_payload(before), _project_payload(after)])
        calls: list[list[str]] = []
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)), mock.patch.object(in_review_mod, "completed_claude_fallback_review", return_value=False), mock.patch.object(in_review_mod, "remove_orphaned_volumes", return_value=([], [])):
            wt_root = Path(tmp)
            owned, foreign = wt_root / "wt-42", wt_root / "wt-43"
            owned.mkdir()
            foreign.mkdir()
            (owned / ".crust-in-review-pr").write_text("42\n", encoding="utf-8")
            res = self._proc(forge, calls, worktree_root=wt_root).process_pr(42)
            self.assertFalse(owned.exists())
            self.assertTrue(foreign.exists())
        self.assertEqual(res["action"], "merged")
        self.assertIn("--match-head-commit", [c for c in calls if c[1:3] == ["pr", "merge"]][0])

        # Same-head retarget visible only in final thread query aborts merge (Droid #2)
        forge_rt = FakeForge(pr_views=[_pr_view(), _pr_view()], threads=[_threads_payload(), _threads_payload(base=BASE_B)], comments=[[_lean(), _fallback()]])
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            self.assertEqual(self._proc(forge_rt, []).process_pr(42)["action"], "toctou_drift")

        # Deleted exact lean-review marker under --require-lean-review aborts merge (Droid #6)
        forge_dl = FakeForge(pr_views=[_pr_view(), _pr_view()], comments=[[_lean()], []])
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            self.assertEqual(self._proc(forge_dl, [], require_lean_review=True).process_pr(42)["action"], "toctou_drift")

    def test_revision_reservation_idempotency_and_cleanup_marker_restore(self):
        captured: list[str | None] = []
        calls: list[list[str]] = []

        def rev_run(argv, timeout=60, stdin_text=None):
            calls.append(list(argv))
            if stdin_text and argv[0] == "rev":
                captured.append(stdin_text)
            return 0, ""

        forge = FakeForge(comments=[[_lean(status="findings", extra="- Fix null check")]])
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            res = InReviewProcessor(REPO, forge=forge, run_fn=rev_run, revision_cmd="rev", max_revisions=2).process_pr(42)
        self.assertEqual(res["action"], "revision_dispatched")
        self.assertTrue(json.loads(captured[0] or "{}")["untrusted"])
        # Late addressed marker or base retarget before revision dispatch aborts (Droid #3)
        ack = _trusted(f"<!-- crust-review-addressed:v1 head={HEAD_A} -->")
        f_ack = FakeForge(pr_views=[_pr_view(), _pr_view()], comments=[[_lean(status="findings", extra="- Fix")], [_lean(status="findings", extra="- Fix"), ack]])
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            self.assertEqual(InReviewProcessor(REPO, forge=f_ack, run_fn=rev_run, revision_cmd="rev").process_pr(42)["action"], "toctou_drift")
        f_rt = FakeForge(pr_views=[_pr_view(), _pr_view(base=BASE_B)], comments=[[_lean(status="findings", extra="- Fix")]])
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            self.assertEqual(InReviewProcessor(REPO, forge=f_rt, run_fn=rev_run, revision_cmd="rev").process_pr(42)["action"], "toctou_drift")
        # Same-head marker yields revision_pending; 2 trusted across heads yields revision_budget_exhausted
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            self.assertEqual(InReviewProcessor(REPO, forge=FakeForge(comments=[[_trusted(f"<!-- crust-in-review-revision:v1 head={HEAD_A} -->"), _lean(status="findings", extra="- Fix")]]), run_fn=rev_run, revision_cmd="rev", max_revisions=2).process_pr(42)["action"], "revision_pending")
            prior = [_trusted(f"<!-- crust-in-review-revision:v1 head={BASE_A} -->"), _trusted(f"<!-- crust-in-review-revision:v1 head={BASE_B} -->")]
            self.assertEqual(InReviewProcessor(REPO, forge=FakeForge(comments=[prior + [_lean(status="findings", extra="- Fix")]]), run_fn=rev_run, revision_cmd="rev", max_revisions=2).process_pr(42)["action"], "revision_budget_exhausted")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            git_wt = root / "wt-99"
            git_wt.mkdir()
            (git_wt / ".git").write_text("gitdir: x\n", encoding="utf-8")
            (git_wt / ".crust-in-review-pr").write_text("99\n", encoding="utf-8")
            rem, warn = cleanup_owned_worktrees(root, pr_number=99, run_fn=lambda _a, timeout=30: (1, "dirty"))
            self.assertEqual(rem, [])
            self.assertTrue((git_wt / ".crust-in-review-pr").is_file())
            self.assertTrue(any("failed to remove git worktree" in w for w in warn))

    def test_concurrent_revision_dispatch_respects_final_slot(self):
        shared_comments = [_lean(status="findings", extra="- Fix race")]
        lock = threading.Lock()
        dispatches = 0
        results: list[str] = []

        class SharedForge(FakeForge):
            def fetch_issue_comments(self, _pr: int):
                with lock:
                    return list(shared_comments)

        def run_fn(argv, timeout=60, stdin_text=None):
            nonlocal dispatches
            if argv[1:3] == ["pr", "comment"]:
                with lock:
                    shared_comments.append(_trusted(stdin_text or ""))
                return 0, ""
            if argv[0] == "rev":
                with lock:
                    dispatches += 1
                time.sleep(0.15)
                return 0, ""
            return 0, ""

        def worker():
            proc = InReviewProcessor(REPO, forge=SharedForge(), run_fn=run_fn, revision_cmd="rev", max_revisions=1)
            results.append(str(proc.process_pr(42)["action"]))

        # Patch outside threads so teardown cannot race across contenders (Droid #4)
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            t1 = threading.Thread(target=worker)
            t2 = threading.Thread(target=worker)
            t1.start()
            t2.start()
            t1.join(timeout=5)
            t2.join(timeout=5)
        self.assertEqual(dispatches, 1)
        self.assertEqual(sorted(results), ["revision_dispatched", "revision_pending"])

    def test_main_validates_project_before_explicit_pr_mutations(self):
        # Explicit PR with truncated project fails before any process_pr call (Droid #9)
        self.assertEqual(in_review_main([]), 2)
        with mock.patch.object(in_review_mod.InReviewProcessor, "verify_maintainer_authority", return_value="LesserLasagna"), mock.patch.object(in_review_mod, "fetch_project_snapshot", side_effect=ValueError("truncated")), mock.patch.object(in_review_mod.InReviewProcessor, "process_pr") as proc_mock:
            self.assertEqual(in_review_main(["42"]), 1)
            proc_mock.assert_not_called()

    def test_conflict_notice_and_ci_rollup_worst_state(self):
        self.assertEqual(self._proc(FakeForge(pr_views=[_pr_view(mergeable="CONFLICTING", merge_state="DIRTY")]), []).process_pr(42)["action"], "conflict_flagged")
        self.assertEqual(self._proc(FakeForge(pr_views=[_pr_view(mergeable="CONFLICTING", merge_state="DIRTY")], comments=[[_trusted(format_conflict_notice_comment(HEAD_A, BASE_A))]]), []).process_pr(42)["action"], "conflict_pending")
        self.assertFalse(evaluate_ci_rollup([], [])[0])
        self.assertFalse(evaluate_ci_rollup([{"__typename": "CheckRun", "name": "gate", "status": "COMPLETED", "conclusion": "FAILURE"}, {"__typename": "CheckRun", "name": "gate", "status": "COMPLETED", "conclusion": "SUCCESS"}], ["gate"])[0])


if __name__ == "__main__":
    unittest.main()
