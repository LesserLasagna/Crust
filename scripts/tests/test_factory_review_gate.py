"""Unit tests for the unified ReviewGate admissibility and readiness helpers."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from factorylib.review_gate import (  # noqa: E402
    GateIntent,
    find_readiness_review_evidence,
)
from factory_delivery_helpers import (  # noqa: E402
    BASE_B,
    HEAD_A,
    StubForge,
    active_comment,
    droid_jobs,
    make_delivery,
    review_run,
    summary_comment,
)

OLD_BASE = "c" * 40


def _threads(bot=(), blocking=(), decision="REVIEW_REQUIRED"):
    return (HEAD_A, {"reviewDecision": decision}, list(bot), list(blocking))


def _lean_findings_comment(head=HEAD_A, base=BASE_B):
    return {
        "body": (
            f"<!-- crust-lean-review:v1 head={head} base={base} status=findings -->\n"
            "## Lean Review (`opus`)\n\n"
            "- **Finding**: fix regression.\n"
        ),
        "author_association": "OWNER",
        "user": {"login": "LesserLasagna"},
        "html_url": "https://github.com/LesserLasagna/Crust/pull/42#issuecomment-1",
    }


class ReviewGateTests(unittest.TestCase):
    def admits_missing_to_pending_transition_after_own_push_while_blocking_new_bot_threads(self):
        reads = {"c": 0}
        pending = active_comment(901)

        def comments_fn(_p):
            reads["c"] += 1
            return [] if reads["c"] == 1 else [pending]

        forge = StubForge(
            comments_fn=comments_fn,
            runs={901: review_run(42, status="queued", conclusion=None)},
        )
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        res = delivery.review_gate().check_admissibility(
            GateIntent.VERIFY_POST_PUSH,
            expected_head=HEAD_A,
            pre_push_verified_bot_ids=frozenset({"f-1"}),
        )
        self.assertEqual(res.verified_bot_ids, frozenset({"f-1"}))
        self.assertEqual(reads["c"], 3)

        # An unverified new bot thread appearing during pending review MUST still fail closed.
        thread_calls = {"n": 0}

        def expanding_threads(_n):
            thread_calls["n"] += 1
            ids = [{"finding_id": "f-1"}]
            if thread_calls["n"] >= 3:
                ids.append({"finding_id": "f-new"})
            return _threads(ids)

        reads["c"] = 0
        _, d_new = make_delivery(forge, threads_fn=expanding_threads)
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            d_new.review_gate().check_admissibility(
                GateIntent.VERIFY_POST_PUSH,
                expected_head=HEAD_A,
                pre_push_verified_bot_ids=frozenset({"f-1"}),
            )

    def validates_intent_and_argument_combinations(self):
        _, delivery = make_delivery(StubForge(), threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unsupported gate intent"):
            delivery.review_gate().check_admissibility("invalid")
        with self.assertRaisesRegex(ValueError, "expected checkpoint head"):
            delivery.review_gate().check_admissibility(
                GateIntent.VERIFY_POST_PUSH, pre_push_verified_bot_ids=frozenset()
            )
        with self.assertRaisesRegex(ValueError, "requires pre_push_verified_bot_ids"):
            delivery.review_gate().check_admissibility(GateIntent.VERIFY_POST_PUSH, expected_head=HEAD_A)
        with self.assertRaisesRegex(ValueError, "only valid with GateIntent.VERIFY_POST_PUSH"):
            delivery.review_gate().check_admissibility(
                GateIntent.VERIFY_EXACT_HEAD,
                expected_head=HEAD_A,
                pre_push_verified_bot_ids=frozenset(),
            )

    def verify_merge_ready_blocks_lean_findings_bot_threads_and_changes_requested(self):
        forge_lean = StubForge(comments_fn=lambda _p: [_lean_findings_comment()])
        _, d_lean = make_delivery(forge_lean, threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            d_lean.review_gate().verify_merge_ready(42, expected_head=HEAD_A, expected_base=BASE_B)

        forge_clean = StubForge(comments_fn=lambda _p: [])
        _, d_bot = make_delivery(forge_clean, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            d_bot.review_gate().verify_merge_ready(42, expected_head=HEAD_A, expected_base=BASE_B)

        _, d_veto = make_delivery(
            forge_clean, threads_fn=lambda _n: _threads(decision="CHANGES_REQUESTED")
        )
        with self.assertRaisesRegex(ValueError, "PR has requested changes"):
            d_veto.review_gate().verify_merge_ready(42, expected_head=HEAD_A, expected_base=BASE_B)

    def blocks_post_push_pending_admission_when_lean_review_finding_arrives(self):
        reads = {"c": 0}
        pending = active_comment(902)
        lean = _lean_findings_comment()

        def comments_fn(_p):
            reads["c"] += 1
            return [pending] if reads["c"] == 1 else [pending, lean]

        forge = StubForge(
            comments_fn=comments_fn,
            runs={902: review_run(42, status="queued", conclusion=None)},
        )
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            delivery.review_gate().check_admissibility(
                GateIntent.VERIFY_POST_PUSH,
                expected_head=HEAD_A,
                pre_push_verified_bot_ids=frozenset({"f-1"}),
            )

        # Dedicated lean-review revision flow (VERIFY_EXACT_HEAD, no pre-push fallback)
        # MUST still be allowed to launch its worker while Droid review is pending.
        forge_rev = StubForge(
            comments_fn=lambda _p: [pending, lean],
            runs={902: review_run(42, status="queued", conclusion=None)},
        )
        ctrl_rev, delivery_rev = make_delivery(forge_rev, threads_fn=lambda _n: _threads())
        ctrl_rev.worker = lambda *_a, **_k: (ctrl_rev.workers.append(_k.get("feedback")), "ok")[1]
        ctrl_rev.adopt = lambda _w: None
        ctrl_rev.commit = lambda _m: None
        with mock.patch.object(delivery_rev, "verify_handoff_invariants"):
            self.assertTrue(delivery_rev.revise_implementation(None, source="lean-review"))
        self.assertEqual(ctrl_rev.state["attempts"]["revision"], 1)
        self.assertEqual(len(ctrl_rev.workers), 1)

        # A maintainer veto arriving while re-reading comments in _admit_pre_push_pending
        # MUST be detected by the trailing live snapshot before admitting.
        veto_state = {"after_comments": False}

        def comments_then_veto(_p):
            if veto_state["after_comments"]:
                veto_state["flag"] = True
            veto_state["after_comments"] = True
            return [pending]

        def threads_after_veto(_n):
            return _threads(
                [{"finding_id": "f-1"}],
                decision="CHANGES_REQUESTED" if veto_state.get("flag") else "REVIEW_REQUIRED",
            )

        forge_veto = StubForge(
            comments_fn=comments_then_veto,
            runs={902: review_run(42, status="queued", conclusion=None)},
        )
        _, d_veto = make_delivery(forge_veto, threads_fn=threads_after_veto)
        with self.assertRaisesRegex(ValueError, "PR has requested changes"):
            d_veto.review_gate().check_admissibility(
                GateIntent.VERIFY_POST_PUSH,
                expected_head=HEAD_A,
                pre_push_verified_bot_ids=frozenset({"f-1"}),
            )

    def rejects_post_push_fallback_when_droid_completes_with_dismissed_finding(self):
        reads = {"c": 0}
        pending = active_comment(903)
        dismissed = summary_comment(
            903,
            [{"id": "f-1", "sev": "P2", "state": "dismissed"}],
            head=HEAD_A,
            base=BASE_B,
        )

        def comments_fn(_p):
            reads["c"] += 1
            return [pending] if reads["c"] == 1 else [dismissed]

        # Second call to runs/903 sees completed summary run.
        run_calls = {"n": 0}

        def run_fn():
            run_calls["n"] += 1
            return (
                review_run(42, status="queued", conclusion=None)
                if run_calls["n"] == 1
                else review_run(42, conclusion="success")
            )

        forge = StubForge(comments_fn=comments_fn, runs={903: run_fn})
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            delivery.review_gate().check_admissibility(
                GateIntent.VERIFY_POST_PUSH,
                expected_head=HEAD_A,
                pre_push_verified_bot_ids=frozenset({"f-1"}),
            )

    def blocks_completed_prepare_worker_when_late_lean_review_arrives(self):
        reads = {"c": 0}
        summary = summary_comment(904, [], head=HEAD_A, base=BASE_B)
        lean = _lean_findings_comment()

        def comments_fn(_p):
            reads["c"] += 1
            return [summary] if reads["c"] == 1 else [summary, lean]

        forge = StubForge(comments_fn=comments_fn, runs={904: review_run(42)})
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            delivery.review_gate().check_admissibility(
                GateIntent.PREPARE_WORKER,
                expected_head=HEAD_A,
                refresh_kind="active_change",
            )

    def blocks_late_lean_finding_after_second_pending_lookup_and_exact_head(self):
        reads = {"c": 0}
        pending = active_comment(905)
        lean = _lean_findings_comment()

        def comments_fn(_p):
            reads["c"] += 1
            # Read 1 (initial) and Read 2 (retry) see only pending Droid marker;
            # Read 3 (post-Actions lean check) sees a late lean-review finding.
            return [pending] if reads["c"] <= 2 else [pending, lean]

        forge = StubForge(
            comments_fn=comments_fn,
            runs={905: review_run(42, status="queued", conclusion=None)},
        )
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            delivery.review_gate().check_admissibility(
                GateIntent.VERIFY_POST_PUSH,
                expected_head=HEAD_A,
                pre_push_verified_bot_ids=frozenset({"f-1"}),
            )

        # Ordinary same-head VERIFY_EXACT_HEAD must also reject late lean findings.
        reads["c"] = 0
        summary = summary_comment(906, [], head=HEAD_A, base=BASE_B)

        def exact_comments(_p):
            reads["c"] += 1
            return [summary] if reads["c"] == 1 else [summary, lean]

        forge_exact = StubForge(comments_fn=exact_comments, runs={906: review_run(42)})
        _, d_exact = make_delivery(forge_exact, threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            d_exact.review_gate().check_admissibility(
                GateIntent.VERIFY_EXACT_HEAD,
                expected_head=HEAD_A,
            )

        # Dedicated VERIFY_REVIEW_REVISION flow stays unblocked even with lean findings.
        _, d_rev = make_delivery(forge_exact, threads_fn=lambda _n: _threads())
        reads["c"] = 0
        res = d_rev.review_gate().check_admissibility(
            GateIntent.VERIFY_REVIEW_REVISION,
            expected_head=HEAD_A,
        )
        self.assertEqual(res.verified_bot_ids, frozenset())

    def blocks_stale_base_thread_appearing_after_lean_check_on_prepare_worker(self):
        stale = summary_comment(
            907,
            [{"id": "f-1", "sev": "P2", "state": "open"}],
            head=HEAD_A,
            base=OLD_BASE,
        )
        thread_calls = {"n": 0}

        def threads_fn(_n):
            thread_calls["n"] += 1
            # Snapshot 1 sees f-1 (enters stale-base branch); Snapshot 2 sees empty (verified=[]);
            # Snapshot 3 (inside _snapshot_after_lean_check) sees f-1 reappear -> MUST fail closed.
            if thread_calls["n"] == 2:
                return _threads()
            return _threads([{"finding_id": "f-1"}])

        forge = StubForge(comments_fn=lambda _p: [stale], runs={907: review_run(42, base=OLD_BASE)})
        ctrl, delivery = make_delivery(forge, threads_fn=threads_fn)
        delivery._is_main_ancestor = lambda _a, _d: True
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            delivery.review_gate().check_admissibility(
                GateIntent.PREPARE_WORKER,
                expected_head=HEAD_A,
                refresh_kind="active_change",
            )
        self.assertEqual(ctrl.workers, [])

    def blocks_late_lean_finding_in_await_review_evidence_and_droid_revision(self):
        summary = summary_comment(908, [], head=HEAD_A, base=BASE_B)
        lean = _lean_findings_comment()
        reads = {"c": 0}

        def await_comments(_p):
            reads["c"] += 1
            return [summary] if reads["c"] == 1 else [summary, lean]

        forge_await = StubForge(comments_fn=await_comments, runs={908: review_run(42)})
        _, d_await = make_delivery(forge_await, threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            d_await.review_gate().await_review_evidence(
                42, HEAD_A, promote=False, expected_base=BASE_B
            )

        open_droid = summary_comment(
            909,
            [
                {
                    "id": "f-1",
                    "sev": "P2",
                    "state": "open",
                    "finding": {
                        "id": "f-1",
                        "title": "Fix README",
                        "severity": "P2",
                        "path": "README.md",
                        "line": 1,
                        "body": "Fix it.",
                        "state": "open",
                    },
                }
            ],
            head=HEAD_A,
            base=BASE_B,
            security_line="Security review: 1 finding.",
        )
        reads["c"] = 0

        def rev_comments(_p):
            reads["c"] += 1
            return [open_droid] if reads["c"] <= 2 else [open_droid, lean]

        forge_rev = StubForge(comments_fn=rev_comments, runs={909: review_run(42)})
        _, d_rev = make_delivery(forge_rev, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        pr = {
            "number": 42,
            "state": "OPEN",
            "isDraft": False,
            "baseRefName": "main",
            "baseRefOid": BASE_B,
            "headRefOid": HEAD_A,
        }
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            d_rev.review_gate().open_review_revision(pr, expected_source="droid-review")

    def rejects_post_push_pending_when_final_comments_change_to_completed_summary(self):
        reads = {"c": 0}
        pending = active_comment(910)
        dismissed = summary_comment(
            910,
            [{"id": "f-1", "sev": "P2", "state": "dismissed"}],
            head=HEAD_A,
            base=BASE_B,
        )

        def comments_fn(_p):
            reads["c"] += 1
            return [pending] if reads["c"] <= 2 else [dismissed]

        forge = StubForge(
            comments_fn=comments_fn,
            runs={910: review_run(42, status="queued", conclusion=None)},
        )
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        with self.assertRaisesRegex(ValueError, "PR comments changed during final review admission"):
            delivery.review_gate().check_admissibility(
                GateIntent.VERIFY_POST_PUSH,
                expected_head=HEAD_A,
                pre_push_verified_bot_ids=frozenset({"f-1"}),
            )

    def readiness_scan_skips_truncated_comments_and_reports_stale_workflow(self):
        class FakeReadinessForge:
            repository = "LesserLasagna/Crust"

            def __init__(self, comments, files, runs):
                self._comments = comments
                self._files = files
                self._runs = runs

            def fetch_issue_comments(self, pr_number):
                comments = self._comments[pr_number]
                if len(comments) >= 100:
                    raise ValueError("review comment readback exceeds its bound")
                return comments

            def api(self, endpoint):
                if endpoint.startswith("actions/workflows/"):
                    return {"total_count": 0, "workflow_runs": []}
                if "/jobs" in endpoint:
                    return droid_jobs()
                if endpoint.startswith("actions/runs/"):
                    run_id = int(endpoint.split("/")[2])
                    return self._runs[run_id]
                raise AssertionError(f"unexpected api call: {endpoint}")

            def read(self, *args):
                if args == (
                    "api",
                    f"repos/{self.repository}/compare/{OLD_BASE}...main",
                    "--jq",
                    "{status: .status}",
                ):
                    return {"status": "ahead"}
                raise AssertionError(f"unexpected read: {args}")

            def file(self, path, ref=None):
                return self._files[(path, ref)]

        wf = ".github/workflows/droid-review.yml"
        summary = summary_comment(700, [], head=HEAD_A, base=OLD_BASE)
        forge = FakeReadinessForge(
            comments={
                1: [{}] * 100,
                2: [summary],
            },
            files={
                (wf, None): "main-workflow",
                (wf, "main"): "main-workflow",
                (wf, HEAD_A): "old-workflow",
                (wf, OLD_BASE): "old-workflow",
            },
            runs={700: review_run(2, base=OLD_BASE)},
        )
        prs = [
            {"number": 1, "headRefOid": HEAD_A, "baseRefOid": BASE_B},
            {"number": 2, "headRefOid": HEAD_A, "baseRefOid": OLD_BASE},
        ]
        result = find_readiness_review_evidence(forge, prs, total_prs=2)
        self.assertEqual(result.status, "stale-workflow")
        self.assertEqual((result.pr_number, result.run_id), (2, 700))


def load_tests(_loader, _tests, _pattern):
    return unittest.TestSuite(
        ReviewGateTests(name)
        for name in (
            "admits_missing_to_pending_transition_after_own_push_while_blocking_new_bot_threads",
            "validates_intent_and_argument_combinations",
            "verify_merge_ready_blocks_lean_findings_bot_threads_and_changes_requested",
            "blocks_post_push_pending_admission_when_lean_review_finding_arrives",
            "rejects_post_push_fallback_when_droid_completes_with_dismissed_finding",
            "blocks_completed_prepare_worker_when_late_lean_review_arrives",
            "blocks_late_lean_finding_after_second_pending_lookup_and_exact_head",
            "blocks_stale_base_thread_appearing_after_lean_check_on_prepare_worker",
            "blocks_late_lean_finding_in_await_review_evidence_and_droid_revision",
            "rejects_post_push_pending_when_final_comments_change_to_completed_summary",
            "readiness_scan_skips_truncated_comments_and_reports_stale_workflow",
        )
    )
