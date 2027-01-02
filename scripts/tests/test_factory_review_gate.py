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
LEAN_MSG, DRIFT_MSG, THREADS_MSG = "unaddressed Claude lean-review findings", "PR comments changed during final review admission", "review threads are unresolved"
F1 = frozenset({"f-1"})
BOT_F1 = ({"finding_id": "f-1"},)


def _threads(bot=(), blocking=(), dec="REVIEW_REQUIRED"):
    return (HEAD_A, {"reviewDecision": dec}, list(bot), list(blocking))

def _t_ok(_n): return _threads()
def _t_f1(_n): return _threads(BOT_F1)


def _queued():
    return review_run(42, status="queued", conclusion=None)


def _summary(rid, state="open", base=BASE_B, finding=None, line="Security review: no findings."):
    item = {"id": "f-1", "sev": "P2", "state": state, **({"finding": finding} if finding else {})}
    return summary_comment(rid, [item], head=HEAD_A, base=base, security_line=line)

def _sc(rid, base=BASE_B): return summary_comment(rid, [], head=HEAD_A, base=base)
def _r42(**k): return review_run(42, **k)


def _lean():
    return {"body": f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=findings -->\n- fix\n", "author_association": "OWNER", "user": {"login": "LesserLasagna"}, "html_url": "https://example.test/c1"}


def g_chk(d, intent, **kw): return d.review_gate().check_admissibility(intent, **kw)

def _mk(cfn, rid, run=None, tf=_t_f1): return make_delivery(StubForge(comments_fn=cfn, runs={rid: run or _queued()}), threads_fn=tf)

def _admit_pp(d, ids=F1):
    return g_chk(d, GateIntent.VERIFY_POST_PUSH, expected_head=HEAD_A, pre_push_verified_bot_ids=ids)


def _seq(seq):
    n = {"i": 0}
    def fn(_p):
        idx = min(n["i"], len(seq) - 1); n["i"] += 1
        return seq[idx]
    return fn, n


class ReviewGateTests(unittest.TestCase):
    def _err(self, msg): return self.assertRaisesRegex(ValueError, msg)
    def admits_missing_to_pending_transition_after_own_push_while_blocking_new_bot_threads(self):
        p = active_comment(901)
        cfn, reads = _seq([[], [p], [p]])
        _, d = _mk(cfn, 901)
        self.assertEqual((_admit_pp(d).verified_bot_ids, reads["i"]), (F1, 3))
        tc = {"n": 0}
        def exp(_n):
            tc["n"] += 1
            return _threads(BOT_F1 + (({"finding_id": "f-new"},) if tc["n"] >= 3 else ()))
        _, dn = _mk(_seq([[], [p], [p]])[0], 901, tf=exp)
        with self._err(THREADS_MSG):
            _admit_pp(dn)

    def validates_intent_and_argument_combinations(self):
        _, d = make_delivery(StubForge(), threads_fn=_t_ok)
        g = d.review_gate()
        for kw, msg in (
            ({"intent": "invalid"}, "unsupported gate intent"),
            ({"intent": GateIntent.VERIFY_POST_PUSH, "pre_push_verified_bot_ids": frozenset()}, "expected checkpoint head"),
            ({"intent": GateIntent.VERIFY_POST_PUSH, "expected_head": HEAD_A}, "requires pre_push_verified_bot_ids"),
            ({"intent": GateIntent.VERIFY_EXACT_HEAD, "expected_head": HEAD_A, "pre_push_verified_bot_ids": frozenset()}, "only valid with GateIntent.VERIFY_POST_PUSH"),
        ):
            with self._err(msg):
                g.check_admissibility(**kw)

    def verify_merge_ready_blocks_lean_findings_bot_threads_and_changes_requested(self):
        clean = StubForge(comments_fn=lambda _p: [])
        for forge, threads, msg in (
            (StubForge(comments_fn=lambda _p: [_lean()]), _threads(), LEAN_MSG),
            (clean, _threads(BOT_F1), THREADS_MSG),
            (clean, _threads(dec="CHANGES_REQUESTED"), "PR has requested changes"),
        ):
            _, d = make_delivery(forge, threads_fn=lambda _n, t=threads: t)
            with self._err(msg):
                d.review_gate().verify_merge_ready(42, expected_head=HEAD_A, expected_base=BASE_B)

    def blocks_post_push_pending_admission_when_lean_review_finding_arrives(self):
        p, lean = active_comment(902), _lean()
        _, d = _mk(_seq([[p], [p, lean]])[0], 902)
        with self._err(LEAN_MSG):
            _admit_pp(d)
        cr, dr = _mk(lambda _p: [p, lean], 902, tf=_t_ok)
        cr.worker = lambda *_a, **_k: (cr.workers.append(_k.get("feedback")), "ok")[1]
        cr.adopt = cr.commit = lambda _x: None
        with mock.patch.object(dr, "verify_handoff_invariants"):
            self.assertTrue(dr.revise_implementation(None, source="lean-review"))
        self.assertEqual((cr.state["attempts"]["revision"], len(cr.workers)), (1, 1))
        st = {"n": 0}
        def cv(_p): st["n"] += 1; return [p]
        _, dv = _mk(cv, 902, tf=lambda _n: _threads(BOT_F1, dec="CHANGES_REQUESTED" if st["n"] >= 2 else "REVIEW_REQUIRED"))
        with self._err("PR has requested changes"):
            _admit_pp(dv)

    def rejects_post_push_fallback_when_droid_completes_with_dismissed_finding(self):
        rc = {"n": 0}
        def rfn(): rc["n"] += 1; return _queued() if rc["n"] == 1 else review_run(42, conclusion="success")
        _, d = _mk(_seq([[active_comment(903)], [_summary(903, "dismissed")]])[0], 903, rfn)
        with self._err(THREADS_MSG):
            _admit_pp(d)

    def blocks_completed_prepare_worker_when_late_lean_review_arrives(self):
        s = _sc(904)
        _, d = _mk(_seq([[s], [s, _lean()]])[0], 904, _r42(), _t_ok)
        with self._err(LEAN_MSG): g_chk(d, GateIntent.PREPARE_WORKER, expected_head=HEAD_A, refresh_kind="active_change")
        _, d2 = _mk(_seq([[_summary(904)], [_summary(904, "dismissed")]])[0], 904, _r42())
        with self._err(DRIFT_MSG): g_chk(d2, GateIntent.PREPARE_WORKER, expected_head=HEAD_A, refresh_kind="active_change")
        _, da = _mk(_seq([[_summary(904)], [_summary(904, "dismissed")]])[0], 904, _r42())
        with self._err(DRIFT_MSG): g_chk(da, GateIntent.ADOPT_EXISTING_PR)
        m = {"id": 88, "user": {"login": "LesserLasagna"}, "author_association": "OWNER", "body": "note"}
        _, dm = _mk(_seq([[_summary(904), m], [_summary(904), {**m, "body": "edited"}]])[0], 904, _r42())
        self.assertEqual(g_chk(dm, GateIntent.PREPARE_WORKER, expected_head=HEAD_A, refresh_kind="active_change").verified_bot_ids, F1)

    def blocks_late_lean_finding_after_second_pending_lookup_and_exact_head(self):
        p, lean = active_comment(905), _lean()
        _, d = _mk(_seq([[p], [p], [p, lean]])[0], 905)
        with self._err(LEAN_MSG): _admit_pp(d)
        s = _sc(906)
        _, dex = _mk(_seq([[s], [s, lean]])[0], 906, _r42(), _t_ok)
        with self._err(LEAN_MSG): g_chk(dex, GateIntent.VERIFY_EXACT_HEAD, expected_head=HEAD_A)
        _, drev = _mk(lambda _p: [s, lean], 906, _r42(), _t_ok)
        self.assertEqual(g_chk(drev, GateIntent.VERIFY_REVIEW_REVISION, expected_head=HEAD_A).verified_bot_ids, frozenset())

    def blocks_stale_base_thread_appearing_after_lean_check_on_prepare_worker(self):
        stale, tc = _summary(907, base=OLD_BASE), {"n": 0}
        def tfn(_n): tc["n"] += 1; return _threads() if tc["n"] == 2 else _threads(BOT_F1)
        ctrl, d = _mk(lambda _p: [stale], 907, _r42(base=OLD_BASE), tfn)
        d._is_main_ancestor = lambda _a, _d: True
        with self._err(THREADS_MSG): g_chk(d, GateIntent.PREPARE_WORKER, expected_head=HEAD_A, refresh_kind="active_change")
        self.assertEqual(ctrl.workers, [])

    def blocks_late_lean_finding_in_await_review_evidence_and_droid_revision(self):
        s, lean, ur = _sc(908), _lean(), "unresolved findings"
        _, daw = _mk(_seq([[s], [s, lean]])[0], 908, _r42(), _t_ok)
        with self._err(LEAN_MSG): daw.review_gate().await_review_evidence(42, HEAD_A, promote=False, expected_base=BASE_B)
        f = {"id": "f-1", "title": "Fix", "severity": "P2", "path": "README.md", "line": 1, "body": "Fix.", "state": "open"}
        od = _summary(909, finding=f, line="Security review: 1 finding.")
        pr = {"number": 42, "state": "OPEN", "isDraft": False, "baseRefName": "main", "baseRefOid": BASE_B, "headRefOid": HEAD_A}
        _, dr = _mk(_seq([[od], [od], [od, lean]])[0], 909, _r42())
        with self._err(LEAN_MSG): dr.review_gate().open_review_revision(pr, expected_source="droid-review")
        _, dd = _mk(_seq([[od], [od], [_sc(909)]])[0], 909, _r42())
        with self._err(DRIFT_MSG): dd.review_gate().open_review_revision(pr, expected_source="droid-review")
        c, dp = _mk(lambda _p: [active_comment(911)], 911)
        c.budget.remaining = lambda n: 0 if n == 5 else 1
        with self._err("external wait budget exhausted"): dp.review_gate().await_review_evidence(42, HEAD_A, promote=False, expected_base=BASE_B)
        _, du = _mk(lambda _p: [od], 909, _r42(), _t_ok)
        with self._err(ur): du.review_gate().evaluate_review_state(pr, [], [], kind="delivery", pending_on_missing=False)
        _, de = _mk(lambda _p: [_summary(909, line="Security review: 1 finding.")], 909, _r42())
        for fn in (lambda: de.review_gate().evaluate_review_state(pr, list(BOT_F1), [], kind="implementation", pending_on_missing=False), lambda: de.review_gate().open_review_revision(pr, expected_source="droid-review")):
            with self._err(ur): fn()

    def rejects_post_push_pending_when_final_comments_change_to_completed_summary(self):
        p = active_comment(910)
        _, d = _mk(_seq([[p], [p], [_summary(910, "dismissed")]])[0], 910)
        with self._err(DRIFT_MSG):
            _admit_pp(d)
        _, dok = _mk(_seq([[p], [p], [{**p, "reactions": {"+1": 1}}]])[0], 910)
        self.assertEqual(_admit_pp(dok).verified_bot_ids, F1)
        pub = {"id": 99, "user": {"login": "stranger"}, "author_association": "NONE", "body": "hi"}
        _, dpub = _mk(_seq([[p, pub], [p, pub], [p, {**pub, "body": "edited"}]])[0], 910)
        self.assertEqual(_admit_pp(dpub).verified_bot_ids, F1)

    def post_advance_veto_restores_attempt_and_score_stage(self):
        from factorylib.controller import Controller
        from factorylib.evidence import validate_checkpoint
        from factorylib.process import Cancelled
        from factorylib.quality import RevisionNeeded
        import tempfile
        items = Controller._bounded_revision_findings([f"s: {'x' * 2048}" for _ in range(105)])
        self.assertTrue(len(items) == 100 and all(len(x) <= 2048 for x in items))
        base_cp = {"version": 1, "repository": "o/r", "issue": 42, "slug": "demo", "work_item": "WI-1", "actor": "o", "base": OLD_BASE, "head": HEAD_A, "branch": "feat/issue-42-demo", "stage": "implement", "delivery_pr": None, "metadata_pr": None, "attempts": {"revision": 1, "main_refresh": 0}, "evidence": [], "blocker": None, "revision": 0, "revision_findings": {"head": HEAD_A, "items": items}}
        validate_checkpoint(base_cp, base_cp)
        c, calls, ran = Controller.__new__(Controller), [], []
        c.issue_number, c.tree, c.owner, c.budget, c.repository, c.git_binary = 42, ROOT, "o", mock.Mock(), "o/r", "git"
        c.state = {"stage": "score", "head": HEAD_A, "branch": "feat/issue-42-demo", "attempts": {"revision": 0}, "reason": "scored", "revision_findings": None}
        c.authorize, c.prepare, c.resume_transition = (lambda: "o"), (lambda _a: {"number": 42}), (lambda s: (s, True))
        c.head_needs_push, c.publish, c.worker = (lambda: False), (lambda **_k: None), (lambda *_a, **_k: ran.append(_k.get("feedback")))
        c.consume_revision_attempt = lambda: c.state["attempts"].__setitem__("revision", 1)
        c._restore_revision_attempt = lambda a, r: (c.state["attempts"].__setitem__("revision", a), calls.append(("restore", a, r)))
        c.advance = lambda st, rs, push=True: calls.append(("adv", st, push))
        c.quality = lambda: mock.Mock(score=mock.Mock(side_effect=RevisionNeeded("score failed", ["fix"])))
        g = mock.Mock(check_admissibility=mock.Mock(side_effect=[mock.Mock(verified_bot_ids=F1), mock.Mock(verified_bot_ids=F1), ValueError("veto")]))
        fd = mock.Mock(prs=lambda _b: [{"number": 42, "state": "OPEN"}], review_gate=lambda: g)
        rf_fix = {"head": HEAD_A, "items": ["fix"]}
        with mock.patch("factorylib.controller.offline"), mock.patch("factorylib.controller.Report") as rep, mock.patch("factorylib.delivery.Delivery", return_value=fd):
            rep.return_value.result.return_value = {"ready": True}
            with self._err("veto"): c.run()
            self.assertEqual((ran, calls, c.state["revision_findings"]), ([], [("adv", "implement", True), ("adv", "score", False), ("restore", 0, "scored")], None))
            calls.clear(); c.state["attempts"]["revision"] = 0
            def rb_fail(st, rs, push=True):
                if st == "score": raise RuntimeError("label fail")
                calls.append(("adv", st, push))
            c.advance = rb_fail
            g.check_admissibility.side_effect = [mock.Mock(verified_bot_ids=F1), mock.Mock(verified_bot_ids=F1), ValueError("veto")]
            with self._err("veto.*failed to restore stage to score.*label fail"): c.run()
            self.assertEqual(c.state["revision_findings"], rf_fix)
            c.advance = lambda st, rs, push=True: calls.append(("adv", st, push))
            calls.clear(); c.state["attempts"]["revision"] = 0
            g.check_admissibility.side_effect = [mock.Mock(verified_bot_ids=F1), mock.Mock(verified_bot_ids=F1), Cancelled("stop")]
            with self.assertRaises(Cancelled): c.run()
            self.assertEqual((calls, c.state["revision_findings"]), ([("adv", "implement", True)], rf_fix))
            c.state["stage"], c.intake, c.adopt, c.commit = "implement", (lambda: None), (lambda _w: None), (lambda _m: None)
            c.resume_transition, c.quality, g.check_admissibility.side_effect = (lambda _s: ("implement", True)), (lambda: mock.Mock(score=mock.Mock(return_value=None))), None
            c.run()
        self.assertIn("fix", ran[0])
        with tempfile.TemporaryDirectory() as td:
            rc = Controller.__new__(Controller)
            rc.issue_number, rc.tree, rc.repository, rc.git_binary, rc.partial_stage = 42, ROOT, "o/r", "git", None
            rc.recovered = {**base_cp, "head": OLD_BASE, "revision_findings": {"head": OLD_BASE, "items": ["old"]}}
            rc.stage, rc.recover_identity, rc.call, rc.clean_env = (lambda: ({"state": "OPEN"}, "implement")), (lambda _s: ("demo", "WI-1")), (lambda *_a, **_k: None), (lambda: {})
            rc.verify_identity = rc.configure_credentials = rc.save = rc.push_checkpoint = rc.publish = (lambda: None)
            rc.pipeline, rc.quality = (lambda *_a: None), (lambda: mock.Mock(gate=lambda: None))
            rc.git = lambda *a: f"{HEAD_A}\trefs/heads/b" if a[:2] == ("ls-remote", "--heads") else (HEAD_A if a == ("rev-parse", "HEAD") else OLD_BASE)
            adv = []; rc.advance = lambda st, rs, push=True: adv.append(st)
            with mock.patch("factorylib.controller.tempfile.mkdtemp", return_value=td):
                Path(td, "checkout/.git/info").mkdir(parents=True)
                rc.prepare("o")
            self.assertIsNone(rc.state["revision_findings"])
            self.assertEqual((rc.state["transition"]["from"], rc.state["transition"]["to"], rc.state["transition"]["head"]), ("implement", "score", HEAD_A))
            self.assertEqual((Controller.resume_transition(rc, "implement"), adv), (("score", True), ["score"]))

    def readiness_scan_skips_truncated_comments_and_reports_stale_workflow(self):
        class FakeForge:
            repository = "LesserLasagna/Crust"

            def __init__(self, *, mode="stale"):
                self.mode = mode

            def fetch_issue_comments(self, n):
                if n == 1:
                    raise ValueError("review comment readback exceeds its bound")
                if self.mode == "passed":
                    return [_sc(701, BASE_B)]
                if self.mode == "missing":
                    return []
                return [_sc(700, OLD_BASE)]

            def api(self, ep):
                if ep.startswith("actions/workflows/"):
                    return {"total_count": 0, "workflow_runs": []}
                if "/jobs" in ep:
                    return droid_jobs()
                return review_run(2, base=BASE_B if self.mode == "passed" else OLD_BASE)

            def read(self, *args):
                assert args == ("api", f"repos/{self.repository}/compare/{OLD_BASE}...main", "--jq", "{status: .status}")
                return {"status": "ahead"}

            def file(self, path, ref=None):
                return "main-wf" if (self.mode == "passed" or ref in (None, "main")) else "old-wf"

        prs = [
            {"number": 1, "headRefOid": HEAD_A, "baseRefOid": BASE_B},
            {"number": 2, "headRefOid": HEAD_A, "baseRefOid": OLD_BASE},
        ]
        stale = find_readiness_review_evidence(FakeForge(mode="stale"), prs, total_prs=2)
        self.assertEqual((stale.status, stale.pr_number, stale.run_id), ("stale-workflow", 2, 700))
        passed = find_readiness_review_evidence(
            FakeForge(mode="passed"),
            [{"number": 2, "headRefOid": HEAD_A, "baseRefOid": BASE_B}],
            total_prs=1,
        )
        self.assertEqual((passed.status, passed.pr_number, passed.run_id), ("passed", 2, 701))
        missing = find_readiness_review_evidence(FakeForge(mode="missing"), prs, total_prs=2)
        self.assertEqual((missing.status, missing.pr_number, missing.run_id), ("missing", None, None))

    def bounded_revision_findings_enforces_long_item_and_json_byte_limits(self):
        import json
        from factorylib.controller import Controller
        from factorylib.evidence import validate_checkpoint

        def _check(items):
            cp = {
                "version": 1, "repository": "o/r", "issue": 42, "slug": "demo",
                "work_item": "WI-1", "actor": "o", "base": OLD_BASE, "head": HEAD_A,
                "branch": "feat/issue-42-demo", "stage": "implement",
                "delivery_pr": None, "metadata_pr": None,
                "attempts": {"revision": 1, "main_refresh": 0},
                "evidence": [], "blocker": None, "revision": 0,
                "revision_findings": {"head": HEAD_A, "items": items},
            }
            validate_checkpoint(cp, cp)

        few_long = Controller._bounded_revision_findings([f"s: {'x' * 2048}" for _ in range(3)])
        _check(few_long)
        self.assertEqual(len(few_long), 3)
        self.assertTrue(all(len(item) == 2048 for item in few_long))

        non_ascii = Controller._bounded_revision_findings(["é\u2603\x7f\x85" * 2000 for _ in range(5)])
        _check(non_ascii)
        self.assertLessEqual(len(json.dumps(non_ascii, allow_nan=False)), 16000)
        self.assertTrue(all("\x7f" not in s and "\x85" not in s for s in non_ascii))


def load_tests(_loader, _tests, _pattern):
    return unittest.TestSuite(ReviewGateTests(k) for k, v in ReviewGateTests.__dict__.items() if callable(v) and not k.startswith("_"))
