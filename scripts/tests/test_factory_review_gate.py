"""Unit tests for the unified ReviewGate admissibility and readiness helpers."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from factorylib.review_gate import GateIntent, find_readiness_review_evidence  # noqa: E402
from factory_delivery_helpers import (  # noqa: E402
    BASE_B, HEAD_A, StubForge, active_comment, droid_jobs, make_delivery, review_run, summary_comment,
)

OLD_BASE = "c" * 40
F1 = frozenset({"f-1"})
BOT_F1 = ({"finding_id": "f-1"},)


def _threads(bot=(), blocking=(), decision="REVIEW_REQUIRED"):
    return (HEAD_A, {"reviewDecision": decision}, list(bot), list(blocking))


def _queued(pr=42):
    return review_run(pr, status="queued", conclusion=None)


def _summary(rid, state="open", *, base=BASE_B, finding=None, line="Security review: no findings."):
    item = {"id": "f-1", "sev": "P2", "state": state}
    if finding is not None:
        item["finding"] = finding
    return summary_comment(rid, [item], head=HEAD_A, base=base, security_line=line)


def _lean():
    return {
        "body": f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=findings -->\n## Lean\n- fix\n",
        "author_association": "OWNER",
        "user": {"login": "LesserLasagna"},
        "html_url": "https://github.com/LesserLasagna/Crust/pull/42#issuecomment-1",
    }


def _admit_pp(delivery, ids=F1):
    return delivery.review_gate().check_admissibility(
        GateIntent.VERIFY_POST_PUSH, expected_head=HEAD_A, pre_push_verified_bot_ids=ids,
    )


def _seq_comments(seq):
    n = {"i": 0}
    def fn(_p):
        idx = min(n["i"], len(seq) - 1)
        n["i"] += 1
        return seq[idx]
    return fn, n


class ReviewGateTests(unittest.TestCase):
    def admits_missing_to_pending_transition_after_own_push_while_blocking_new_bot_threads(self):
        pending = active_comment(901)
        cfn, reads = _seq_comments([[], [pending], [pending]])
        forge = StubForge(comments_fn=cfn, runs={901: _queued()})
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads(BOT_F1))
        self.assertEqual(_admit_pp(delivery).verified_bot_ids, F1)
        self.assertEqual(reads["i"], 3)

        tc = {"n": 0}
        def expanding(_n):
            tc["n"] += 1
            return _threads(BOT_F1 + (({"finding_id": "f-new"},) if tc["n"] >= 3 else ()))

        cfn2, _ = _seq_comments([[], [pending], [pending]])
        _, d_new = make_delivery(StubForge(comments_fn=cfn2, runs={901: _queued()}), threads_fn=expanding)
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            _admit_pp(d_new)

    def validates_intent_and_argument_combinations(self):
        _, d = make_delivery(StubForge(), threads_fn=lambda _n: _threads())
        g = d.review_gate()
        for kwargs, msg in (
            ({"intent": "invalid"}, "unsupported gate intent"),
            ({"intent": GateIntent.VERIFY_POST_PUSH, "pre_push_verified_bot_ids": frozenset()}, "expected checkpoint head"),
            ({"intent": GateIntent.VERIFY_POST_PUSH, "expected_head": HEAD_A}, "requires pre_push_verified_bot_ids"),
            ({"intent": GateIntent.VERIFY_EXACT_HEAD, "expected_head": HEAD_A, "pre_push_verified_bot_ids": frozenset()}, "only valid with GateIntent.VERIFY_POST_PUSH"),
        ):
            with self.assertRaisesRegex(ValueError, msg):
                g.check_admissibility(**kwargs)

    def verify_merge_ready_blocks_lean_findings_bot_threads_and_changes_requested(self):
        clean = StubForge(comments_fn=lambda _p: [])
        cases = (
            (StubForge(comments_fn=lambda _p: [_lean()]), _threads(), "unaddressed Claude lean-review findings"),
            (clean, _threads(BOT_F1), "review threads are unresolved"),
            (clean, _threads(decision="CHANGES_REQUESTED"), "PR has requested changes"),
        )
        for forge, threads, msg in cases:
            _, d = make_delivery(forge, threads_fn=lambda _n, t=threads: t)
            with self.assertRaisesRegex(ValueError, msg):
                d.review_gate().verify_merge_ready(42, expected_head=HEAD_A, expected_base=BASE_B)

    def blocks_post_push_pending_admission_when_lean_review_finding_arrives(self):
        pending, lean = active_comment(902), _lean()
        cfn, _ = _seq_comments([[pending], [pending, lean]])
        _, d = make_delivery(StubForge(comments_fn=cfn, runs={902: _queued()}), threads_fn=lambda _n: _threads(BOT_F1))
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            _admit_pp(d)

        ctrl_r, d_r = make_delivery(
            StubForge(comments_fn=lambda _p: [pending, lean], runs={902: _queued()}), threads_fn=lambda _n: _threads(),
        )
        ctrl_r.worker = lambda *_a, **_k: (ctrl_r.workers.append(_k.get("feedback")), "ok")[1]
        ctrl_r.adopt = lambda _w: None
        ctrl_r.commit = lambda _m: None
        with mock.patch.object(d_r, "verify_handoff_invariants"):
            self.assertTrue(d_r.revise_implementation(None, source="lean-review"))
        self.assertEqual((ctrl_r.state["attempts"]["revision"], len(ctrl_r.workers)), (1, 1))

        st = {"n": 0}
        def c_veto(_p):
            st["n"] += 1
            return [pending]
        def t_veto(_n):
            return _threads(BOT_F1, decision="CHANGES_REQUESTED" if st["n"] >= 2 else "REVIEW_REQUIRED")
        _, d_v = make_delivery(StubForge(comments_fn=c_veto, runs={902: _queued()}), threads_fn=t_veto)
        with self.assertRaisesRegex(ValueError, "PR has requested changes"):
            _admit_pp(d_v)

    def rejects_post_push_fallback_when_droid_completes_with_dismissed_finding(self):
        cfn, _ = _seq_comments([[active_comment(903)], [_summary(903, "dismissed")]])
        rc = {"n": 0}
        def run_fn():
            rc["n"] += 1
            return _queued() if rc["n"] == 1 else review_run(42, conclusion="success")
        _, d = make_delivery(StubForge(comments_fn=cfn, runs={903: run_fn}), threads_fn=lambda _n: _threads(BOT_F1))
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            _admit_pp(d)

    def blocks_completed_prepare_worker_when_late_lean_review_arrives(self):
        s = summary_comment(904, [], head=HEAD_A, base=BASE_B)
        cfn, _ = _seq_comments([[s], [s, _lean()]])
        _, d = make_delivery(StubForge(comments_fn=cfn, runs={904: review_run(42)}), threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            d.review_gate().check_admissibility(GateIntent.PREPARE_WORKER, expected_head=HEAD_A, refresh_kind="active_change")

    def blocks_late_lean_finding_after_second_pending_lookup_and_exact_head(self):
        p, lean = active_comment(905), _lean()
        cfn, _ = _seq_comments([[p], [p], [p, lean]])
        _, d = make_delivery(StubForge(comments_fn=cfn, runs={905: _queued()}), threads_fn=lambda _n: _threads(BOT_F1))
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            _admit_pp(d)

        s = summary_comment(906, [], head=HEAD_A, base=BASE_B)
        ex, _ = _seq_comments([[s], [s, lean]])
        f_ex = StubForge(comments_fn=ex, runs={906: review_run(42)})
        _, d_ex = make_delivery(f_ex, threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            d_ex.review_gate().check_admissibility(GateIntent.VERIFY_EXACT_HEAD, expected_head=HEAD_A)

        ex2, _ = _seq_comments([[s], [s, lean]])
        _, d_rev = make_delivery(StubForge(comments_fn=ex2, runs={906: review_run(42)}), threads_fn=lambda _n: _threads())
        res = d_rev.review_gate().check_admissibility(GateIntent.VERIFY_REVIEW_REVISION, expected_head=HEAD_A)
        self.assertEqual(res.verified_bot_ids, frozenset())

    def blocks_stale_base_thread_appearing_after_lean_check_on_prepare_worker(self):
        stale = _summary(907, "open", base=OLD_BASE)
        tc = {"n": 0}
        def tfn(_n):
            tc["n"] += 1
            return _threads() if tc["n"] == 2 else _threads(BOT_F1)
        ctrl, d = make_delivery(StubForge(comments_fn=lambda _p: [stale], runs={907: review_run(42, base=OLD_BASE)}), threads_fn=tfn)
        d._is_main_ancestor = lambda _a, _d: True
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            d.review_gate().check_admissibility(GateIntent.PREPARE_WORKER, expected_head=HEAD_A, refresh_kind="active_change")
        self.assertEqual(ctrl.workers, [])

    def blocks_late_lean_finding_in_await_review_evidence_and_droid_revision(self):
        s, lean = summary_comment(908, [], head=HEAD_A, base=BASE_B), _lean()
        cfn, _ = _seq_comments([[s], [s, lean]])
        _, d_aw = make_delivery(StubForge(comments_fn=cfn, runs={908: review_run(42)}), threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            d_aw.review_gate().await_review_evidence(42, HEAD_A, promote=False, expected_base=BASE_B)

        finding = {"id": "f-1", "title": "Fix", "severity": "P2", "path": "README.md", "line": 1, "body": "Fix.", "state": "open"}
        od = _summary(909, "open", finding=finding, line="Security review: 1 finding.")
        rcfn, _ = _seq_comments([[od], [od], [od, lean]])
        _, d_rev = make_delivery(StubForge(comments_fn=rcfn, runs={909: review_run(42)}), threads_fn=lambda _n: _threads(BOT_F1))
        pr = {"number": 42, "state": "OPEN", "isDraft": False, "baseRefName": "main", "baseRefOid": BASE_B, "headRefOid": HEAD_A}
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            d_rev.review_gate().open_review_revision(pr, expected_source="droid-review")

    def rejects_post_push_pending_when_final_comments_change_to_completed_summary(self):
        p = active_comment(910)
        cfn, _ = _seq_comments([[p], [p], [_summary(910, "dismissed")]])
        _, d = make_delivery(StubForge(comments_fn=cfn, runs={910: _queued()}), threads_fn=lambda _n: _threads(BOT_F1))
        with self.assertRaisesRegex(ValueError, "PR comments changed during final review admission"):
            _admit_pp(d)

    def readiness_scan_skips_truncated_comments_and_reports_stale_workflow(self):
        class FakeForge:
            repository = "LesserLasagna/Crust"
            def fetch_issue_comments(self, n):
                if n == 1:
                    raise ValueError("review comment readback exceeds its bound")
                return [summary_comment(700, [], head=HEAD_A, base=OLD_BASE)]
            def api(self, ep):
                if ep.startswith("actions/workflows/"):
                    return {"total_count": 0, "workflow_runs": []}
                if "/jobs" in ep:
                    return droid_jobs()
                return review_run(2, base=OLD_BASE)
            def read(self, *args):
                assert args == ("api", f"repos/{self.repository}/compare/{OLD_BASE}...main", "--jq", "{status: .status}")
                return {"status": "ahead"}
            def file(self, path, ref=None):
                return "main-wf" if ref in (None, "main") else "old-wf"

        prs = [{"number": 1, "headRefOid": HEAD_A, "baseRefOid": BASE_B}, {"number": 2, "headRefOid": HEAD_A, "baseRefOid": OLD_BASE}]
        res = find_readiness_review_evidence(FakeForge(), prs, total_prs=2)
        self.assertEqual((res.status, res.pr_number, res.run_id), ("stale-workflow", 2, 700))


def load_tests(_loader, _tests, _pattern):
    return unittest.TestSuite(ReviewGateTests(name) for name in (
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
    ))
