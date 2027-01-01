"""Offline unit tests for automated In Review PR processing."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import factorylib.in_review as in_review_mod  # noqa: E402
from factorylib.forge import ReviewEvidenceMissing, ReviewEvidencePending  # noqa: E402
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

HEAD_A = "a" * 40
BASE_A = "b" * 40
BASE_B = "c" * 40


def _trusted(body: str, *, assoc: str = "OWNER", login: str = "LesserLasagna") -> dict[str, object]:
    return {"author_association": assoc, "body": body, "user": {"login": login}, "html_url": "https://example.test/c"}


def _lean(head: str = HEAD_A, base: str = BASE_A, status: str = "clean", extra: str = "") -> dict[str, object]:
    body = f"<!-- crust-lean-review:v1 head={head} base={base} status={status} -->"
    if extra:
        body = f"{body}\n{extra}"
    return _trusted(body)


def _fallback_clean(head: str = HEAD_A) -> dict[str, object]:
    body = (
        f"<!-- crust-claude-fallback:v1 head={head} status=clean -->\n"
        "### Standards\nOK.\n### Spec\nOK.\n### Blocking Findings\nNone.\nVerdict: CLEAN"
    )
    return {"author_association": "NONE", "user": {"login": "github-actions[bot]"}, "body": body}


def _fallback_findings(head: str = HEAD_A) -> dict[str, object]:
    body = (
        f"<!-- crust-claude-fallback:v1 head={head} status=findings -->\n"
        "### Standards\nIssue.\n### Spec\nOK.\n### Blocking Findings\n- Bug found\nVerdict: FINDINGS"
    )
    return {"author_association": "NONE", "user": {"login": "github-actions[bot]"}, "body": body}


def _project_payload(
    nodes: list[dict[str, object]],
    *,
    has_next: bool = False,
    total_count: int | None = None,
) -> dict[str, object]:
    return {
        "data": {
            "user": {
                "projectV2": {
                    "id": "PVT_1",
                    "field": {
                        "id": "PVTSSF_1",
                        "options": [
                            {"id": "opt_review", "name": "In Review"},
                            {"id": "opt_done", "name": "Done"},
                        ],
                    },
                    "items": {
                        "totalCount": len(nodes) if total_count is None else total_count,
                        "pageInfo": {"hasNextPage": has_next},
                        "nodes": nodes,
                    },
                }
            }
        }
    }


def _pr_view(
    *,
    pr_number: int = 42,
    state: str = "OPEN",
    is_draft: bool = False,
    head: str = HEAD_A,
    base: str = BASE_A,
    base_ref: str = "main",
    mergeable: str = "MERGEABLE",
    merge_state: str = "CLEAN",
    author: dict[str, object] | None = None,
    body: str = "Closes #10",
    closing: list[dict[str, object]] | None = None,
    rollup: list[dict[str, object]] | None = None,
) -> dict[str, object]:
    return {
        "number": pr_number,
        "state": state,
        "isDraft": is_draft,
        "headRefOid": head,
        "baseRefName": base_ref,
        "baseRefOid": base,
        "mergeable": mergeable,
        "mergeStateStatus": merge_state,
        "reviewDecision": None,
        "isCrossRepository": False,
        "author": author if author is not None else {"__typename": "User", "login": "LesserLasagna"},
        "body": body,
        "closingIssuesReferences": closing if closing is not None else [{"number": 10}],
        "statusCheckRollup": rollup if rollup is not None else [
            {"__typename": "CheckRun", "name": "gate", "status": "COMPLETED", "conclusion": "SUCCESS"}
        ],
    }


def _threads_payload(
    *, unresolved: int = 0, decision: str | None = None
) -> dict[str, object]:
    nodes = [
        {"id": f"T{i}", "isResolved": i >= unresolved, "path": "a.py", "line": i + 1}
        for i in range(max(unresolved, 1))
    ]
    if unresolved == 0:
        nodes = [{"id": "T0", "isResolved": True, "path": "a.py", "line": 1}]
    return {
        "data": {
            "repository": {
                "pullRequest": {
                    "state": "OPEN",
                    "headRefOid": HEAD_A,
                    "baseRefOid": BASE_A,
                    "reviewDecision": decision,
                    "reviewThreads": {"pageInfo": {"hasNextPage": False}, "nodes": nodes},
                }
            }
        }
    }


class FakeForge:
    def __init__(
        self,
        *,
        pr_views: list[dict[str, object]] | None = None,
        threads: list[dict[str, object]] | None = None,
        comments: list[list[dict[str, object]]] | None = None,
        rules: list[dict[str, object]] | None = None,
        project_snapshots: list[dict[str, object]] | None = None,
        open_prs: list[dict[str, object]] | None = None,
    ) -> None:
        self.pr_views = list(pr_views or [_pr_view()])
        self.threads = list(threads or [_threads_payload()])
        self.comments = list(comments or [[]])
        self.rules = rules if rules is not None else [
            {"type": "required_status_checks", "parameters": {"required_status_checks": [{"context": "gate"}]}}
        ]
        self.project_snapshots = list(project_snapshots or [_project_payload([])])
        self.open_prs = list(open_prs or [])
        self.mutations: list[tuple[str, ...]] = []
        self._pr_idx = 0
        self._th_idx = 0
        self._c_idx = 0
        self._proj_idx = 0

    def _take(self, items: list[dict[str, object]], idx_attr: str) -> dict[str, object]:
        idx = getattr(self, idx_attr)
        if idx < len(items) - 1:
            setattr(self, idx_attr, idx + 1)
        return items[min(idx, len(items) - 1)]

    def read(self, *args: str) -> object:
        if args[:2] == ("pr", "view"):
            return self._take(self.pr_views, "_pr_idx")
        if args[:2] == ("pr", "list"):
            return self.open_prs
        if args[:2] == ("api", "graphql"):
            joined = " ".join(args)
            if "updateProjectV2ItemFieldValue" in joined:
                self.mutations.append(args)
                return {"data": {"updateProjectV2ItemFieldValue": {"projectV2Item": {"id": "ok"}}}}
            if "projectV2" in joined:
                return self._take(self.project_snapshots, "_proj_idx")
            return self._take(self.threads, "_th_idx")
        raise AssertionError(f"unexpected forge.read: {args}")

    def fetch_issue_comments(self, _pr: int) -> list[dict[str, object]]:
        idx = self._c_idx
        if idx < len(self.comments) - 1:
            self._c_idx = idx + 1
        return list(self.comments[min(idx, len(self.comments) - 1)])

    def main_rules(self) -> list[dict[str, object]]:
        return self.rules


class InReviewProjectTests(unittest.TestCase):
    def test_fetch_project_snapshot_fails_closed_on_truncation(self):
        forge_next = FakeForge(project_snapshots=[_project_payload([], has_next=True)])
        with self.assertRaisesRegex(ValueError, "hasNextPage"):
            fetch_project_snapshot(forge_next, "LesserLasagna", 4)
        forge_count = FakeForge(project_snapshots=[_project_payload([], has_next=False, total_count=5)])
        with self.assertRaisesRegex(ValueError, "0/5"):
            fetch_project_snapshot(forge_count, "LesserLasagna", 4)

    def test_discover_in_review_prs_includes_direct_prs_and_closing_issues(self):
        nodes = [
            {
                "id": "item_pr",
                "fieldValueByName": {"name": "In Review"},
                "content": {"__typename": "PullRequest", "number": 42, "state": "OPEN", "isDraft": False,
                            "isCrossRepository": False,
                            "repository": {"nameWithOwner": "LesserLasagna/Crust"}},
            },
            {
                "id": "item_fork",
                "fieldValueByName": {"name": "In Review"},
                "content": {"__typename": "PullRequest", "number": 88, "state": "OPEN", "isDraft": False,
                            "isCrossRepository": True,
                            "repository": {"nameWithOwner": "LesserLasagna/Crust"}},
            },
            {
                "id": "item_issue",
                "fieldValueByName": {"name": "In Review"},
                "content": {"__typename": "Issue", "number": 10, "state": "OPEN",
                            "repository": {"nameWithOwner": "LesserLasagna/Crust"}},
            },
            {
                "id": "item_draft",
                "fieldValueByName": {"name": "In Review"},
                "content": {"__typename": "PullRequest", "number": 99, "state": "OPEN", "isDraft": True,
                            "isCrossRepository": False,
                            "repository": {"nameWithOwner": "LesserLasagna/Crust"}},
            },
            {
                "id": "item_other_repo",
                "fieldValueByName": {"name": "In Review"},
                "content": {"__typename": "PullRequest", "number": 77, "state": "OPEN", "isDraft": False,
                            "isCrossRepository": False,
                            "repository": {"nameWithOwner": "Other/Repo"}},
            },
        ]
        open_prs = [
            {"number": 55, "isDraft": False, "isCrossRepository": False, "closingIssuesReferences": [{"number": 10}]},
            {"number": 66, "isDraft": False, "isCrossRepository": True, "closingIssuesReferences": [{"number": 10}]},
        ]
        forge = FakeForge(project_snapshots=[_project_payload(nodes)], open_prs=open_prs)
        self.assertEqual(discover_in_review_prs(forge, "LesserLasagna/Crust", "LesserLasagna", 4), [42, 55])

    def test_sync_project_done_updates_pr_and_closing_issue_with_readback(self):
        before = [
            {"id": "item_pr", "fieldValueByName": {"name": "In Review"},
             "content": {"__typename": "PullRequest", "number": 42,
                         "repository": {"nameWithOwner": "LesserLasagna/Crust"}}},
            {"id": "item_issue", "fieldValueByName": {"name": "In Review"},
             "content": {"__typename": "Issue", "number": 10,
                         "repository": {"nameWithOwner": "LesserLasagna/Crust"}}},
        ]
        after = [
            {"id": "item_pr", "fieldValueByName": {"name": "Done"},
             "content": {"__typename": "PullRequest", "number": 42,
                         "repository": {"nameWithOwner": "LesserLasagna/Crust"}}},
            {"id": "item_issue", "fieldValueByName": {"name": "Done"},
             "content": {"__typename": "Issue", "number": 10,
                         "repository": {"nameWithOwner": "LesserLasagna/Crust"}}},
        ]
        forge = FakeForge(project_snapshots=[_project_payload(before), _project_payload(after)])
        synced = sync_project_done(forge, "LesserLasagna/Crust", "LesserLasagna", 4, 42, [10])
        self.assertEqual(synced, ["PR #42", "Issue #10"])
        self.assertEqual(len(forge.mutations), 2)

        # Readback mismatch fails closed
        forge_bad = FakeForge(project_snapshots=[_project_payload(before), _project_payload(before)])
        with self.assertRaisesRegex(ValueError, "readback failed"):
            sync_project_done(forge_bad, "LesserLasagna/Crust", "LesserLasagna", 4, 42, [10])


class InReviewProcessorTests(unittest.TestCase):
    def _make_processor(self, forge: FakeForge, calls: list[list[str]], **kwargs):
        def fake_run(argv, timeout=60, stdin_text=None):
            calls.append(list(argv))
            if "api" in argv and "user" in argv:
                return 0, "LesserLasagna\n"
            if any("/permission" in part for part in argv):
                return 0, "admin\n"
            return 0, ""

        return InReviewProcessor(
            "LesserLasagna/Crust",
            forge=forge,
            run_fn=fake_run,
            remove_volumes_fn=lambda _docker: (["crust-factory-target-" + "0" * 32], []),
            **kwargs,
        )

    def test_verify_maintainer_authority_rejects_non_writer_and_actor_mismatch(self):
        forge = FakeForge()

        def deny_run(argv, timeout=60, stdin_text=None):
            if "user" in argv:
                return 0, "outsider\n"
            return 0, "read\n"

        proc = InReviewProcessor("LesserLasagna/Crust", forge=forge, run_fn=deny_run)
        with self.assertRaisesRegex(ValueError, "lacks maintainer write permission"):
            proc.verify_maintainer_authority()

        def spoof_run(argv, timeout=60, stdin_text=None):
            if "user" in argv:
                return 0, "outsider\n"
            return 0, "admin\n"

        proc_mismatch = InReviewProcessor(
            "LesserLasagna/Crust", actor="LesserLasagna", forge=forge, run_fn=spoof_run
        )
        with self.assertRaisesRegex(ValueError, "does not match requested --actor"):
            proc_mismatch.verify_maintainer_authority()

    def test_skips_cross_repository_fork_pr(self):
        pr = _pr_view()
        pr["isCrossRepository"] = True
        forge = FakeForge(pr_views=[pr])
        calls: list[list[str]] = []
        res = self._make_processor(forge, calls).process_pr(42)
        self.assertEqual(res["action"], "skipped_cross_repo")
        self.assertEqual(calls, [])

    def test_delegates_factory_delivery_marker_prs(self):
        forge = FakeForge(pr_views=[_pr_view(body="<!-- crust-factory-delivery:v1 issue=12 kind=implementation -->")])
        calls: list[list[str]] = []
        proc = self._make_processor(forge, calls)
        res = proc.process_pr(42)
        self.assertEqual(res["action"], "delegated_factory")
        self.assertEqual(calls, [])

    def test_dependabot_conflict_requests_rebase_once_and_enforces_cap(self):
        # Real `gh pr view --json author` shape for Dependabot.
        dep = {"is_bot": True, "login": "app/dependabot"}
        forge = FakeForge(pr_views=[_pr_view(author=dep, mergeable="CONFLICTING", merge_state="DIRTY")])
        calls: list[list[str]] = []
        proc = self._make_processor(forge, calls)
        res = proc.process_pr(42)
        self.assertEqual(res["action"], "rebase_requested")
        self.assertTrue(any("@dependabot rebase" in arg for cmd in calls for arg in cmd))

        # Already requested for same (head, base)
        forge2 = FakeForge(
            pr_views=[_pr_view(author=dep, mergeable="CONFLICTING", merge_state="DIRTY")],
            comments=[[_trusted(format_dependabot_rebase_comment(HEAD_A, BASE_A))]],
        )
        calls2: list[list[str]] = []
        self.assertEqual(self._make_processor(forge2, calls2).process_pr(42)["action"], "waiting_rebase")
        self.assertEqual(calls2, [])

        # Rebase cap reached (3 prior requests on other bases)
        prior = [_trusted(format_dependabot_rebase_comment(HEAD_A, str(i) * 40)) for i in range(3)]
        forge3 = FakeForge(
            pr_views=[_pr_view(author=dep, mergeable="CONFLICTING", merge_state="DIRTY")],
            comments=[prior],
        )
        calls3: list[list[str]] = []
        self.assertEqual(self._make_processor(forge3, calls3).process_pr(42)["action"], "conflict_blocked")
        self.assertEqual(calls3, [])

    def test_non_dependabot_conflict_posts_idempotent_notice(self):
        forge = FakeForge(pr_views=[_pr_view(mergeable="CONFLICTING", merge_state="DIRTY")])
        calls: list[list[str]] = []
        self.assertEqual(self._make_processor(forge, calls).process_pr(42)["action"], "conflict_flagged")
        self.assertTrue(any("crust-in-review-conflict:v1" in arg for cmd in calls for arg in cmd))

        forge2 = FakeForge(
            pr_views=[_pr_view(mergeable="CONFLICTING", merge_state="DIRTY")],
            comments=[[_trusted(format_conflict_notice_comment(HEAD_A, BASE_A))]],
        )
        calls2: list[list[str]] = []
        self.assertEqual(self._make_processor(forge2, calls2).process_pr(42)["action"], "conflict_pending")
        self.assertEqual(calls2, [])

    def test_dependabot_green_ci_triggers_droid_review_once(self):
        dep = {"is_bot": True, "login": "app/dependabot"}
        forge = FakeForge(
            pr_views=[_pr_view(author=dep)],
            comments=[[_lean()]],
        )
        calls: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("missing")):
            res = self._make_processor(forge, calls).process_pr(42)
        self.assertEqual(res["action"], "review_triggered")
        self.assertTrue(any("@droid review" in arg for cmd in calls for arg in cmd))

        # Already triggered for head -> waiting_review
        forge2 = FakeForge(
            pr_views=[_pr_view(author=dep)],
            comments=[[_lean(), _trusted(format_dependabot_review_comment(HEAD_A))]],
        )
        calls2: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("missing")):
            self.assertEqual(self._make_processor(forge2, calls2).process_pr(42)["action"], "waiting_review")
        self.assertEqual(calls2, [])

    def test_spoofed_dependabot_user_does_not_trigger_bot_automation(self):
        spoof = {"__typename": "User", "login": "dependabot[bot]"}
        forge = FakeForge(pr_views=[_pr_view(author=spoof)], comments=[[_lean()]])
        calls: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("missing")):
            res = self._make_processor(forge, calls).process_pr(42)
        self.assertEqual(res["action"], "waiting_review")
        self.assertEqual(calls, [])

    def test_merges_clean_pr_syncs_done_and_cleans_up(self):
        before = [
            {"id": "item_pr", "fieldValueByName": {"name": "In Review"},
             "content": {"__typename": "PullRequest", "number": 42,
                         "repository": {"nameWithOwner": "LesserLasagna/Crust"}}},
            {"id": "item_issue", "fieldValueByName": {"name": "In Review"},
             "content": {"__typename": "Issue", "number": 10,
                         "repository": {"nameWithOwner": "LesserLasagna/Crust"}}},
        ]
        after = [
            {"id": "item_pr", "fieldValueByName": {"name": "Done"},
             "content": {"__typename": "PullRequest", "number": 42,
                         "repository": {"nameWithOwner": "LesserLasagna/Crust"}}},
            {"id": "item_issue", "fieldValueByName": {"name": "Done"},
             "content": {"__typename": "Issue", "number": 10,
                         "repository": {"nameWithOwner": "LesserLasagna/Crust"}}},
        ]
        forge = FakeForge(
            pr_views=[_pr_view(), _pr_view()],
            comments=[[_lean(), _fallback_clean()]],
            project_snapshots=[_project_payload(before), _project_payload(after)],
        )
        calls: list[list[str]] = []
        with tempfile.TemporaryDirectory() as tmp:
            wt_root = Path(tmp)
            owned = wt_root / "wt-42"
            owned.mkdir()
            foreign = wt_root / "wt-43"
            foreign.mkdir()
            with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("missing")):
                res = self._make_processor(forge, calls, worktree_root=wt_root).process_pr(42)
            self.assertFalse(owned.exists())
            self.assertTrue(foreign.exists())
        self.assertEqual(res["action"], "merged")
        self.assertEqual(res["project_synced"], ["PR #42", "Issue #10"])
        merge_calls = [cmd for cmd in calls if cmd[1:3] == ["pr", "merge"]]
        self.assertEqual(len(merge_calls), 1)
        self.assertIn("--squash", merge_calls[0])
        self.assertIn("--delete-branch", merge_calls[0])
        self.assertIn("--match-head-commit", merge_calls[0])
        self.assertIn(HEAD_A, merge_calls[0])

    def test_toctou_drift_aborts_merge(self):
        forge = FakeForge(
            pr_views=[_pr_view(head=HEAD_A), _pr_view(head=BASE_B)],
            comments=[[_lean(), _fallback_clean()]],
        )
        calls: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidencePending("p")):
            res = self._make_processor(forge, calls).process_pr(42)
        self.assertEqual(res["action"], "toctou_drift")
        self.assertEqual(calls, [])

        # Late factory-delivery marker added before merge aborts merge
        forge_marker = FakeForge(
            pr_views=[_pr_view(), _pr_view(body="<!-- crust-factory-delivery:v1 issue=9 kind=implementation -->")],
            comments=[[_lean(), _fallback_clean()]],
        )
        calls_m: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("missing")):
            res_m = self._make_processor(forge_marker, calls_m).process_pr(42)
        self.assertEqual(res_m["action"], "toctou_drift")
        self.assertEqual(calls_m, [])

        # Late CI failure aborts merge
        bad_ci = _pr_view(rollup=[{"__typename": "CheckRun", "name": "gate", "status": "COMPLETED", "conclusion": "FAILURE"}])
        forge_ci = FakeForge(pr_views=[_pr_view(), bad_ci], comments=[[_lean(), _fallback_clean()]])
        calls_c: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("missing")):
            res_c = self._make_processor(forge_ci, calls_c).process_pr(42)
        self.assertEqual(res_c["action"], "toctou_drift")
        self.assertEqual(calls_c, [])

    def test_post_merge_sync_error_reports_merged_and_is_retryable(self):
        before = [
            {"id": "item_pr", "fieldValueByName": {"name": "In Review"},
             "content": {"__typename": "PullRequest", "number": 42,
                         "repository": {"nameWithOwner": "LesserLasagna/Crust"}}},
        ]
        after = [
            {"id": "item_pr", "fieldValueByName": {"name": "Done"},
             "content": {"__typename": "PullRequest", "number": 42,
                         "repository": {"nameWithOwner": "LesserLasagna/Crust"}}},
        ]
        forge = FakeForge(
            pr_views=[_pr_view(), _pr_view()],
            comments=[[_lean(), _fallback_clean()]],
            project_snapshots=[_project_payload(before), _project_payload(before)],
        )
        calls: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("missing")):
            res = self._make_processor(forge, calls).process_pr(42)
        self.assertEqual(res["action"], "merged")
        self.assertIn("readback failed", str(res["project_sync_error"]))

        # Retrying on MERGED PR retries Done sync cleanly
        forge_retry = FakeForge(
            pr_views=[_pr_view(state="MERGED")],
            project_snapshots=[_project_payload(before), _project_payload(after)],
        )
        calls_r: list[list[str]] = []
        res_r = self._make_processor(forge_retry, calls_r).process_pr(42)
        self.assertEqual(res_r["action"], "merged_synced")
        self.assertEqual(res_r["project_synced"], ["PR #42"])

    def test_dry_run_and_no_merge_do_not_mutate(self):
        forge = FakeForge(comments=[[_fallback_clean()]])
        calls: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("missing")):
            res = self._make_processor(forge, calls, dry_run=True).process_pr(42)
        self.assertEqual(res["action"], "ready_to_merge")
        self.assertTrue(res["would_run_lean_review"])
        self.assertEqual(calls, [])

        forge_nm = FakeForge(comments=[[_lean(), _fallback_clean()]])
        calls_nm: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", side_effect=ReviewEvidenceMissing("missing")):
            res_nm = self._make_processor(forge_nm, calls_nm, no_merge=True).process_pr(42)
        self.assertEqual(res_nm["action"], "ready_to_merge")
        self.assertEqual(calls_nm, [])

    def test_findings_pending_and_bounded_revision_dispatch(self):
        forge = FakeForge(comments=[[_lean(status="findings", extra="- Fix null handling"), _fallback_clean()]])
        calls: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            self.assertEqual(self._make_processor(forge, calls).process_pr(42)["action"], "findings_pending")

        # Revision hook receives untrusted JSON payload on stdin
        captured: list[str | None] = []

        def rev_run(argv, timeout=60, stdin_text=None):
            calls.append(list(argv))
            if stdin_text is not None:
                captured.append(stdin_text)
            return 0, ""

        forge2 = FakeForge(comments=[[_lean(status="findings", extra="- Fix null handling"), _fallback_clean()]])
        proc2 = InReviewProcessor(
            "LesserLasagna/Crust",
            forge=forge2,
            run_fn=rev_run,
            revision_cmd="fake-reviser --apply",
            max_revisions=2,
        )
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            res2 = proc2.process_pr(42)
        self.assertEqual(res2["action"], "revision_dispatched")
        payload = json.loads(captured[0] or "{}")
        self.assertTrue(payload["untrusted"])
        self.assertEqual(payload["findings"], ["Fix null handling"])

        # Exhausted revision budget persists across heads and ignores untrusted markers
        prior = [
            _trusted(f"<!-- crust-in-review-revision:v1 head={BASE_A} -->\nAttempt 1"),
            _trusted(f"<!-- crust-in-review-revision:v1 head={BASE_B} -->\nAttempt 2"),
        ]
        forge3 = FakeForge(comments=[prior + [_lean(status="findings", extra="- Fix null handling")]])
        proc3 = InReviewProcessor(
            "LesserLasagna/Crust",
            forge=forge3,
            run_fn=rev_run,
            revision_cmd="fake-reviser --apply",
            max_revisions=2,
        )
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            self.assertEqual(proc3.process_pr(42)["action"], "revision_budget_exhausted")

        # Untrusted revision markers do not exhaust budget
        untrusted_prior = [
            _trusted(f"<!-- crust-in-review-revision:v1 head={HEAD_A} -->\nFake {i}", assoc="NONE")
            for i in range(5)
        ]
        forge4 = FakeForge(comments=[untrusted_prior + [_lean(status="findings", extra="- Fix null handling")]])
        proc4 = InReviewProcessor(
            "LesserLasagna/Crust",
            forge=forge4,
            run_fn=rev_run,
            revision_cmd="fake-reviser --apply",
            max_revisions=2,
        )
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            self.assertEqual(proc4.process_pr(42)["action"], "revision_dispatched")

    def test_blocking_fallback_and_ci_rollup_gate_merge(self):
        ok, detail = evaluate_ci_rollup(
            [{"__typename": "CheckRun", "name": "gate", "status": "COMPLETED", "conclusion": "FAILURE"}],
            ["gate"],
        )
        self.assertFalse(ok)
        self.assertIn("gate", detail)
        ok_status, _ = evaluate_ci_rollup(
            [{"__typename": "StatusContext", "context": "gate", "state": "SUCCESS"}],
            ["gate"],
        )
        self.assertTrue(ok_status)

        forge = FakeForge(comments=[[_lean(), _fallback_findings()]])
        calls: list[list[str]] = []
        with mock.patch.object(in_review_mod, "completed_review_details", return_value=(1, {}, True)):
            self.assertEqual(self._make_processor(forge, calls).process_pr(42)["action"], "findings_pending")

    def test_cleanup_owned_worktrees_skips_symlinks_and_foreign_dirs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "wt"
            root.mkdir()
            outside = Path(tmp) / "outside"
            outside.mkdir()
            link = root / "link"
            link.symlink_to(outside)
            owned = root / "wt-42"
            owned.mkdir()
            foreign = root / "other-project"
            foreign.mkdir()
            removed, warnings = cleanup_owned_worktrees(root, pr_number=42)
            self.assertEqual(removed, [str(owned)])
            self.assertTrue(foreign.exists())
            self.assertTrue(outside.exists())
            self.assertTrue(any("symlink" in w for w in warnings))

    def test_cli_requires_pr_or_all(self):
        self.assertEqual(in_review_main([]), 2)


if __name__ == "__main__":
    unittest.main()
