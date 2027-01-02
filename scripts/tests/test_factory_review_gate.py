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


def _threads(bot=(), blocking=(), dec="REVIEW_REQUIRED"):
    return (HEAD_A, {"reviewDecision": dec}, list(bot), list(blocking))


def _queued():
    return review_run(42, status="queued", conclusion=None)


def _summary(rid, state="open", base=BASE_B, finding=None, line="Security review: no findings."):
    item = {"id": "f-1", "sev": "P2", "state": state, **({"finding": finding} if finding else {})}
    return summary_comment(rid, [item], head=HEAD_A, base=base, security_line=line)


def _lean():
    return {"body": f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=findings -->\n- fix\n", "author_association": "OWNER", "user": {"login": "LesserLasagna"}, "html_url": "https://example.test/c1"}


def _admit_pp(d, ids=F1):
    return d.review_gate().check_admissibility(GateIntent.VERIFY_POST_PUSH, expected_head=HEAD_A, pre_push_verified_bot_ids=ids)


def _seq(seq):
    n = {"i": 0}
    def fn(_p):
        idx = min(n["i"], len(seq) - 1); n["i"] += 1
        return seq[idx]
    return fn, n


class ReviewGateTests(unittest.TestCase):
    def admits_missing_to_pending_transition_after_own_push_while_blocking_new_bot_threads(self):
        p = active_comment(901)
        cfn, reads = _seq([[], [p], [p]])
        _, d = make_delivery(StubForge(comments_fn=cfn, runs={901: _queued()}), threads_fn=lambda _n: _threads(BOT_F1))
        self.assertEqual((_admit_pp(d).verified_bot_ids, reads["i"]), (F1, 3))
        tc = {"n": 0}
        def exp(_n):
            tc["n"] += 1
            return _threads(BOT_F1 + (({"finding_id": "f-new"},) if tc["n"] >= 3 else ()))
        _, dn = make_delivery(StubForge(comments_fn=_seq([[], [p], [p]])[0], runs={901: _queued()}), threads_fn=exp)
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            _admit_pp(dn)

    def validates_intent_and_argument_combinations(self):
        _, d = make_delivery(StubForge(), threads_fn=lambda _n: _threads())
        g = d.review_gate()
        for kw, msg in (
            ({"intent": "invalid"}, "unsupported gate intent"),
            ({"intent": GateIntent.VERIFY_POST_PUSH, "pre_push_verified_bot_ids": frozenset()}, "expected checkpoint head"),
            ({"intent": GateIntent.VERIFY_POST_PUSH, "expected_head": HEAD_A}, "requires pre_push_verified_bot_ids"),
            ({"intent": GateIntent.VERIFY_EXACT_HEAD, "expected_head": HEAD_A, "pre_push_verified_bot_ids": frozenset()}, "only valid with GateIntent.VERIFY_POST_PUSH"),
        ):
            with self.assertRaisesRegex(ValueError, msg):
                g.check_admissibility(**kw)

    def verify_merge_ready_blocks_lean_findings_bot_threads_and_changes_requested(self):
        clean = StubForge(comments_fn=lambda _p: [])
        for forge, threads, msg in (
            (StubForge(comments_fn=lambda _p: [_lean()]), _threads(), "unaddressed Claude lean-review findings"),
            (clean, _threads(BOT_F1), "review threads are unresolved"),
            (clean, _threads(dec="CHANGES_REQUESTED"), "PR has requested changes"),
        ):
            _, d = make_delivery(forge, threads_fn=lambda _n, t=threads: t)
            with self.assertRaisesRegex(ValueError, msg):
                d.review_gate().verify_merge_ready(42, expected_head=HEAD_A, expected_base=BASE_B)

    def blocks_post_push_pending_admission_when_lean_review_finding_arrives(self):
        p, lean = active_comment(902), _lean()
        _, d = make_delivery(StubForge(comments_fn=_seq([[p], [p, lean]])[0], runs={902: _queued()}), threads_fn=lambda _n: _threads(BOT_F1))
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            _admit_pp(d)
        cr, dr = make_delivery(StubForge(comments_fn=lambda _p: [p, lean], runs={902: _queued()}), threads_fn=lambda _n: _threads())
        cr.worker = lambda *_a, **_k: (cr.workers.append(_k.get("feedback")), "ok")[1]
        cr.adopt = cr.commit = lambda _x: None
        with mock.patch.object(dr, "verify_handoff_invariants"):
            self.assertTrue(dr.revise_implementation(None, source="lean-review"))
        self.assertEqual((cr.state["attempts"]["revision"], len(cr.workers)), (1, 1))
        st = {"n": 0}
        def cv(_p): st["n"] += 1; return [p]
        _, dv = make_delivery(StubForge(comments_fn=cv, runs={902: _queued()}), threads_fn=lambda _n: _threads(BOT_F1, dec="CHANGES_REQUESTED" if st["n"] >= 2 else "REVIEW_REQUIRED"))
        with self.assertRaisesRegex(ValueError, "PR has requested changes"):
            _admit_pp(dv)

    def rejects_post_push_fallback_when_droid_completes_with_dismissed_finding(self):
        rc = {"n": 0}
        def rfn(): rc["n"] += 1; return _queued() if rc["n"] == 1 else review_run(42, conclusion="success")
        _, d = make_delivery(StubForge(comments_fn=_seq([[active_comment(903)], [_summary(903, "dismissed")]])[0], runs={903: rfn}), threads_fn=lambda _n: _threads(BOT_F1))
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            _admit_pp(d)

    def blocks_completed_prepare_worker_when_late_lean_review_arrives(self):
        s = summary_comment(904, [], head=HEAD_A, base=BASE_B)
        _, d = make_delivery(StubForge(comments_fn=_seq([[s], [s, _lean()]])[0], runs={904: review_run(42)}), threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            d.review_gate().check_admissibility(GateIntent.PREPARE_WORKER, expected_head=HEAD_A, refresh_kind="active_change")

    def blocks_late_lean_finding_after_second_pending_lookup_and_exact_head(self):
        p, lean = active_comment(905), _lean()
        _, d = make_delivery(StubForge(comments_fn=_seq([[p], [p], [p, lean]])[0], runs={905: _queued()}), threads_fn=lambda _n: _threads(BOT_F1))
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            _admit_pp(d)
        s = summary_comment(906, [], head=HEAD_A, base=BASE_B)
        _, dex = make_delivery(StubForge(comments_fn=_seq([[s], [s, lean]])[0], runs={906: review_run(42)}), threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            dex.review_gate().check_admissibility(GateIntent.VERIFY_EXACT_HEAD, expected_head=HEAD_A)
        _, drev = make_delivery(StubForge(comments_fn=_seq([[s], [s, lean]])[0], runs={906: review_run(42)}), threads_fn=lambda _n: _threads())
        self.assertEqual(drev.review_gate().check_admissibility(GateIntent.VERIFY_REVIEW_REVISION, expected_head=HEAD_A).verified_bot_ids, frozenset())

    def blocks_stale_base_thread_appearing_after_lean_check_on_prepare_worker(self):
        stale, tc = _summary(907, "open", base=OLD_BASE), {"n": 0}
        def tfn(_n): tc["n"] += 1; return _threads() if tc["n"] == 2 else _threads(BOT_F1)
        ctrl, d = make_delivery(StubForge(comments_fn=lambda _p: [stale], runs={907: review_run(42, base=OLD_BASE)}), threads_fn=tfn)
        d._is_main_ancestor = lambda _a, _d: True
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            d.review_gate().check_admissibility(GateIntent.PREPARE_WORKER, expected_head=HEAD_A, refresh_kind="active_change")
        self.assertEqual(ctrl.workers, [])

    def blocks_late_lean_finding_in_await_review_evidence_and_droid_revision(self):
        s, lean = summary_comment(908, [], head=HEAD_A, base=BASE_B), _lean()
        _, daw = make_delivery(StubForge(comments_fn=_seq([[s], [s, lean]])[0], runs={908: review_run(42)}), threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            daw.review_gate().await_review_evidence(42, HEAD_A, promote=False, expected_base=BASE_B)
        f = {"id": "f-1", "title": "Fix", "severity": "P2", "path": "README.md", "line": 1, "body": "Fix.", "state": "open"}
        od = _summary(909, "open", finding=f, line="Security review: 1 finding.")
        pr = {"number": 42, "state": "OPEN", "isDraft": False, "baseRefName": "main", "baseRefOid": BASE_B, "headRefOid": HEAD_A}
        _, dr = make_delivery(StubForge(comments_fn=_seq([[od], [od], [od, lean]])[0], runs={909: review_run(42)}), threads_fn=lambda _n: _threads(BOT_F1))
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            dr.review_gate().open_review_revision(pr, expected_source="droid-review")
        _, dd = make_delivery(StubForge(comments_fn=_seq([[od], [od], [summary_comment(909, [], head=HEAD_A, base=BASE_B)]])[0], runs={909: review_run(42)}), threads_fn=lambda _n: _threads(BOT_F1))
        with self.assertRaisesRegex(ValueError, "PR comments changed during final review admission"):
            dd.review_gate().open_review_revision(pr, expected_source="droid-review")

    def rejects_post_push_pending_when_final_comments_change_to_completed_summary(self):
        p = active_comment(910)
        _, d = make_delivery(StubForge(comments_fn=_seq([[p], [p], [_summary(910, "dismissed")]])[0], runs={910: _queued()}), threads_fn=lambda _n: _threads(BOT_F1))
        with self.assertRaisesRegex(ValueError, "PR comments changed during final review admission"):
            _admit_pp(d)
        _, dok = make_delivery(StubForge(comments_fn=_seq([[p], [p], [{**p, "reactions": {"+1": 1}}]])[0], runs={910: _queued()}), threads_fn=lambda _n: _threads(BOT_F1))
        self.assertEqual(_admit_pp(dok).verified_bot_ids, F1)

    def post_advance_veto_restores_attempt_and_score_stage(self):
        from factorylib.controller import Controller
        from factorylib.quality import RevisionNeeded
        c, calls, ran = Controller.__new__(Controller), [], []
        c.issue_number, c.tree, c.owner, c.budget = 42, ROOT, "o", mock.Mock()
        c.state = {"stage": "score", "head": HEAD_A, "branch": "feat/issue-42-demo", "attempts": {"revision": 0}, "reason": "scored"}
        c.authorize, c.prepare, c.resume_transition = (lambda: "o"), (lambda _a: {"number": 42}), (lambda s: (s, True))
        c.head_needs_push, c.publish, c.worker = (lambda: False), (lambda **_k: None), (lambda *_a, **_k: ran.append(1))
        c.consume_revision_attempt = lambda: c.state["attempts"].__setitem__("revision", 1)
        c._restore_revision_attempt = lambda a, r: (c.state["attempts"].__setitem__("revision", a), calls.append(("restore", a, r)))
        c.advance = lambda st, rs, push=True: calls.append(("adv", st, push))
        c.quality = lambda: mock.Mock(score=mock.Mock(side_effect=RevisionNeeded(["fix"])))
        g = mock.Mock(check_admissibility=mock.Mock(side_effect=[mock.Mock(verified_bot_ids=F1), mock.Mock(verified_bot_ids=F1), ValueError("veto")]))
        fd = mock.Mock(prs=lambda _b: [{"number": 42, "state": "OPEN"}], review_gate=lambda: g)
        with mock.patch("factorylib.controller.offline"), mock.patch("factorylib.controller.Report") as rep, mock.patch("factorylib.delivery.Delivery", return_value=fd):
            rep.return_value.result.return_value = {"ready": True}
            with self.assertRaisesRegex(ValueError, "veto"):
                c.run()
        self.assertEqual((ran, calls), ([], [("adv", "implement", True), ("restore", 0, "scored"), ("adv", "score", False)]))

    def readiness_scan_skips_truncated_comments_and_reports_stale_workflow(self):
        class FakeForge:
            repository = "LesserLasagna/Crust"
            def fetch_issue_comments(self, n):
                if n == 1: raise ValueError("review comment readback exceeds its bound")
                return [summary_comment(700, [], head=HEAD_A, base=OLD_BASE)]
            def api(self, ep):
                return {"total_count": 0, "workflow_runs": []} if ep.startswith("actions/workflows/") else (droid_jobs() if "/jobs" in ep else review_run(2, base=OLD_BASE))
            def read(self, *args):
                assert args == ("api", f"repos/{self.repository}/compare/{OLD_BASE}...main", "--jq", "{status: .status}")
                return {"status": "ahead"}
            def file(self, path, ref=None):
                return "main-wf" if ref in (None, "main") else "old-wf"
        res = find_readiness_review_evidence(FakeForge(), [{"number": 1, "headRefOid": HEAD_A, "baseRefOid": BASE_B}, {"number": 2, "headRefOid": HEAD_A, "baseRefOid": OLD_BASE}], total_prs=2)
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
        "post_advance_veto_restores_attempt_and_score_stage",
        "readiness_scan_skips_truncated_comments_and_reports_stale_workflow",
    ))
