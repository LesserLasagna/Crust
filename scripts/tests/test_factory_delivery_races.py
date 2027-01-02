"""Unit tests for Slice 4 promoted-draft review wait, stale-base refresh, and pre-push races."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import factorylib.review_gate as review_gate_mod  # noqa: E402
from factorylib.delivery import (  # noqa: E402
    Pending, ReviewRevisionNeeded, RevisionNeeded, StaleBaseDuringReviewWait,
)
from factorylib.review_gate import GateIntent  # noqa: E402
from factorylib.forge import (  # noqa: E402
    ReviewEvidenceMissing, ReviewEvidencePending, completed_review_details,
)
from factory_delivery_helpers import (  # noqa: E402
    BASE_B, HEAD_A, StubForge, active_comment, make_delivery, pr_view,
    review_run, summary_comment,
)

OLD_BASE = "c" * 40
NEW_BASE = "d" * 40
HEAD_2 = "2" * 40


def _open(run_id, *, head=HEAD_A, base=BASE_B, fid="f-1"):
    finding = {"id": fid, "title": "Fix README", "severity": "P2",
               "path": "README.md", "line": 1, "body": "Fix it.", "state": "open"}
    return summary_comment(run_id, [{"id": fid, "sev": "P2", "state": "open", "finding": finding}],
                           head=head, base=base, security_line="Security review: 1 finding.")


def _threads(bot=(), blocking=(), decision="REVIEW_REQUIRED"):
    return (HEAD_A, {"reviewDecision": decision}, list(bot), list(blocking))


def _ancestry_ok(ctrl, *, head_has_main=False):
    ctrl.git_binary = "git"
    ctrl.checkout = ROOT
    ctrl.clean_env = lambda: {}
    ctrl.execute = lambda cmd, **_kw: (
        (0 if head_has_main or cmd[-2:] != ["origin/main", "HEAD"] else 1, "")
    )


class DeliveryRaceTests(unittest.TestCase):
    def waits_through_in_progress_review_run_on_promoted_draft_and_admits_postpush_pending(self):
        statuses = iter(["in_progress", "in_progress", "completed"])
        seen = {"n": 0}

        def run_fn():
            seen["n"] += 1
            st = next(statuses, "completed")
            return review_run(42, status=st, conclusion="success" if st == "completed" else None)

        forge_p = StubForge(comments_fn=lambda _p: [_open(777)], runs={777: review_run(42, status="in_progress", conclusion=None)})
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(forge_p, [_open(777)], HEAD_A, 42, "main", BASE_B, require_resolved=False)

        ready = []
        forge_w = StubForge(comments_fn=lambda _p: [_open(777)], runs={777: run_fn})
        ctrl, delivery = make_delivery(forge_w, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        delivery.forge = lambda *a: ready.append(a)
        with mock.patch.object(review_gate_mod.time, "sleep", lambda _s: None):
            verified = delivery.review_gate().await_review_evidence(42, HEAD_A, promote=True, expected_base=BASE_B)
        self.assertEqual(ready, [("pr", "ready", "42")])
        self.assertEqual(verified, frozenset({"f-1"}))
        self.assertGreaterEqual(seen["n"], 2)

        _, dp = make_delivery(forge_p, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        res = dp.review_gate().check_admissibility(
            GateIntent.VERIFY_POST_PUSH,
            expected_head=HEAD_A,
            pre_push_verified_bot_ids=frozenset({"f-1"}),
        )
        self.assertEqual(res.verified_bot_ids, frozenset({"f-1"}))
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            dp.review_gate().check_admissibility(GateIntent.VERIFY_EXACT_HEAD, expected_head=HEAD_A)

    def rejects_human_veto_arriving_during_promoted_draft_review_verification(self):
        for veto, expected in (("human-thread", "review threads are unresolved"),
                               ("changes-requested", "PR has requested changes")):
            with self.subTest(veto=veto):
                calls = {"n": 0}

                def read_t(_n):
                    calls["n"] += 1
                    if calls["n"] >= 2:
                        return _threads(blocking=[{"id": "PRRT_h"}]) if veto == "human-thread" else _threads([{"finding_id": "f-1"}], decision="CHANGES_REQUESTED")
                    return _threads([{"finding_id": "f-1"}])

                forge = StubForge(comments_fn=lambda _p: [_open(778)], runs={778: review_run(42)})
                _, delivery = make_delivery(forge, threads_fn=read_t)
                delivery.forge = lambda *_a: None
                with self.assertRaisesRegex(ValueError, expected):
                    delivery.review_gate().await_review_evidence(42, HEAD_A, promote=True, expected_base=BASE_B)

    def rejects_promoted_draft_review_evidence_completed_after_wait_deadline(self):
        forge = StubForge(comments_fn=lambda _p: [_open(780)], runs={780: review_run(42)})
        _, delivery = make_delivery(forge, wait_seconds=10, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        delivery.forge = lambda *_a: None
        ticks = iter([100.0, 100.0, 100.0, 100.0, 111.0, 111.0])
        with mock.patch.object(review_gate_mod.time, "monotonic", side_effect=lambda: next(ticks, 111.0)):
            with self.assertRaisesRegex(ValueError, "completed after wait deadline"):
                delivery.review_gate().await_review_evidence(42, HEAD_A, promote=True, expected_base=BASE_B)

    def rejects_maintainer_veto_arriving_during_completed_review_evidence_lookup(self):
        for mode, veto, expected in (
            ("direct", "human-thread", "review threads are unresolved"),
            ("direct", "changes-requested", "PR has requested changes"),
            ("prepush-fallback", "human-thread", "review threads are unresolved"),
            ("prepush-pending", "changes-requested", "PR has requested changes"),
        ):
            with self.subTest(mode=mode, veto=veto):
                calls = {"n": 0}

                def read_t(_n):
                    calls["n"] += 1
                    if calls["n"] >= 2:
                        return _threads(blocking=[{"id": "PRRT_h"}]) if veto == "human-thread" else _threads([{"finding_id": "f-1"}], decision="CHANGES_REQUESTED")
                    return _threads([{"finding_id": "f-1"}])

                if mode == "prepush-pending":
                    comments = lambda _p: [active_comment(782)]
                    runs = {782: review_run(42, status="queued", conclusion=None)}
                else:
                    comments = (lambda _p: []) if mode == "prepush-fallback" else (lambda _p: [_open(781)])
                    runs = {781: review_run(42)}
                forge = StubForge(comments_fn=comments, runs=runs)
                _, delivery = make_delivery(forge, threads_fn=read_t)
                with self.assertRaisesRegex(ValueError, expected):
                    intent = GateIntent.VERIFY_POST_PUSH if mode.startswith("prepush") else GateIntent.VERIFY_EXACT_HEAD
                    delivery.review_gate().check_admissibility(
                        intent,
                        expected_head=HEAD_A,
                        pre_push_verified_bot_ids=frozenset({"f-1"}) if mode.startswith("prepush") else None,
                    )

    def classifies_active_droid_review_marker_as_pending_and_admits_postpush_verified_threads(self):
        comment = active_comment(790)
        forge_q = StubForge(comments_fn=lambda _p: [comment], runs={790: review_run(42, status="queued", conclusion=None)})
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(forge_q, [comment], HEAD_A, 42, "main", BASE_B, require_resolved=False)
        for conclusion in ("failure", "cancelled"):
            with self.subTest(conclusion=conclusion):
                forge_f = StubForge(comments_fn=lambda _p: [comment], runs={790: review_run(42, conclusion=conclusion)})
                with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                    completed_review_details(forge_f, [comment], HEAD_A, 42, "main", BASE_B, require_resolved=False)
                self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))
        _, delivery = make_delivery(forge_q, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        res = delivery.review_gate().check_admissibility(
            GateIntent.VERIFY_POST_PUSH,
            expected_head=HEAD_A,
            pre_push_verified_bot_ids=frozenset({"f-1"}),
        )
        self.assertEqual(res.verified_bot_ids, frozenset({"f-1"}))
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            delivery.review_gate().check_admissibility(GateIntent.VERIFY_EXACT_HEAD, expected_head=HEAD_A)

    def adopts_ready_pr_with_verified_stale_base_bot_threads_for_main_refresh_without_authorizing_worker(self):
        forge = StubForge(comments_fn=lambda _p: [_open(800, base=OLD_BASE)], runs={800: review_run(42, base=OLD_BASE)})
        ctrl, delivery = make_delivery(forge, base=NEW_BASE, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        _ancestry_ok(ctrl)
        result = delivery.review_gate().check_admissibility(GateIntent.ADOPT_EXISTING_PR)
        self.assertEqual(result.verified_bot_ids, frozenset({"f-1"}))
        self.assertEqual(result.admitted_stale_base, OLD_BASE)
        self.assertFalse(hasattr(delivery, "_admitted_stale_base"))
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            delivery.review_gate().check_admissibility(GateIntent.VERIFY_EXACT_HEAD)

    def rejects_draft_promotion_when_maintainer_veto_arrives_during_evidence_lookup(self):
        calls = {"n": 0}

        def read_t(_n):
            calls["n"] += 1
            return _threads([{"finding_id": "f-1"}], decision="CHANGES_REQUESTED") if calls["n"] >= 2 else _threads([{"finding_id": "f-1"}])

        forge = StubForge(comments_fn=lambda _p: [], runs={})
        _, delivery = make_delivery(forge, view_fn=lambda n: pr_view(n, is_draft=True), threads_fn=read_t)
        promoted = []
        delivery.forge = lambda *a: promoted.append(a)
        with self.assertRaisesRegex(ValueError, "PR has requested changes"):
            delivery.review_gate().check_admissibility(GateIntent.PREPARE_WORKER)
        self.assertEqual(promoted, [])

    def enforces_promoted_draft_wait_deadline_transport_timeout_and_main_movement(self):
        forge = StubForge(comments_fn=lambda _p: [])
        ctrl, delivery = make_delivery(forge, wait_seconds=5, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        delivery.forge = lambda *_a: None
        seen_timeouts = []
        orig_git = ctrl.git

        def git_spy(*args, **kwargs):
            if args[:2] == ("ls-remote", "origin"):
                seen_timeouts.append(kwargs.get("timeout"))
                return f"{BASE_B}\trefs/heads/main"
            return orig_git(*args)

        ctrl.git = git_spy
        ticks = iter([100.0, 100.0, 100.0, 106.0])
        with mock.patch.object(review_gate_mod.time, "monotonic", side_effect=lambda: next(ticks, 106.0)):
            with self.assertRaisesRegex(ValueError, "external wait budget exhausted"):
                delivery.review_gate().await_review_evidence(42, HEAD_A, promote=True, expected_base=BASE_B)
        self.assertTrue(any(t is not None and t <= 30 for t in seen_timeouts))

        ctrl.git = lambda *a, **kw: f"{NEW_BASE}\trefs/heads/main" if a[:2] == ("ls-remote", "origin") else orig_git(*a)
        with self.assertRaises(StaleBaseDuringReviewWait) as moved:
            delivery.review_gate().await_review_evidence(42, HEAD_A, promote=True, expected_base=BASE_B)
        self.assertFalse(moved.exception.promoted)

    def refreshes_stale_base_pr_with_bot_findings_before_scorer_revision_and_delivers(self):
        refreshed = []
        forge = StubForge(comments_fn=lambda _p: [_open(810, base=OLD_BASE)], runs={810: review_run(42, base=OLD_BASE)})
        ctrl, delivery = make_delivery(forge, base=NEW_BASE, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        _ancestry_ok(ctrl)
        delivery.refresh_stale_base_pr = lambda br, num, sb, **kw: (refreshed.append((br, num, sb, kw.get("kind"))), ctrl.state.__setitem__("head", HEAD_2), frozenset())[2]
        self.assertFalse(delivery.revise_implementation(RevisionNeeded(["stale"]), source="scorers"))
        self.assertEqual(refreshed, [("feat/issue-42-demo", 42, OLD_BASE, "implementation")])
        self.assertEqual(ctrl.workers, [])

    def rechecks_review_evidence_after_live_refresh_before_prepush_fallback(self):
        reads = {"c": 0}
        dismissed = summary_comment(820, [{"id": "f-1", "sev": "P2", "state": "dismissed"}])

        def comments_fn(_p):
            reads["c"] += 1
            return [] if reads["c"] == 1 else [dismissed]

        forge = StubForge(comments_fn=comments_fn, runs={820: review_run(42)})
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            delivery.review_gate().check_admissibility(
                GateIntent.VERIFY_POST_PUSH,
                expected_head=HEAD_A,
                pre_push_verified_bot_ids=frozenset({"f-1"}),
            )
        self.assertEqual(reads["c"], 3)

    def recovers_promoted_draft_after_main_movement_in_scorer_and_partial_handoff(self):
        for refresh_kind, expected_stage in (("active_change", None), ("partial_handoff", "score")):
            with self.subTest(refresh_kind=refresh_kind):
                captured = []
                forge = StubForge(comments_fn=lambda _p: [])
                ctrl, delivery = make_delivery(
                    forge, view_fn=lambda n: pr_view(n, is_draft=True),
                    threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
                _ancestry_ok(ctrl)
                delivery.review_gate().await_review_evidence = mock.Mock(side_effect=StaleBaseDuringReviewWait(OLD_BASE, promoted=True))
                delivery.refresh_stale_base_pr = lambda br, num, sb, **kw: (captured.append((kw.get("kind"), kw.get("checkpoint_stage"), kw.get("promote"))), frozenset())[1]
                delivery.review_gate().check_admissibility(GateIntent.PREPARE_WORKER, refresh_kind=refresh_kind)
                self.assertEqual(captured, [(refresh_kind, expected_stage, False)])

    def preserves_stale_base_retry_signal_when_main_advances_during_final_review_read(self):
        calls = {"n": 0}

        def view_fn(num):
            calls["n"] += 1
            return pr_view(num, base=NEW_BASE if calls["n"] >= 2 else OLD_BASE)

        forge = StubForge(comments_fn=lambda _p: [_open(830, base=OLD_BASE)], runs={830: review_run(42, base=OLD_BASE)})
        _, delivery = make_delivery(forge, base=OLD_BASE, view_fn=view_fn, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        delivery.forge = lambda *_a: None
        with self.assertRaises(StaleBaseDuringReviewWait) as exc:
            delivery.review_gate().await_review_evidence(42, HEAD_A, promote=True, expected_base=OLD_BASE)
        self.assertEqual(exc.exception.stale_base, OLD_BASE)

    def propagates_terminal_review_verification_and_actions_errors_through_revision_and_wait(self):
        self.assertFalse(hasattr(ReviewRevisionNeeded(["finding"]), "open_finding_ids"))
        reads = {"c": 0}

        def api_err(endpoint):
            if endpoint.startswith("actions/runs/"):
                raise ValueError("Actions API 403 forbidden")
            return orig_api(endpoint)

        forge = StubForge(comments_fn=lambda _p: (reads.__setitem__("c", reads["c"] + 1), [_open(840)])[1],
                          runs={840: review_run(42)})
        orig_api = forge.api
        forge.api = api_err
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        with self.assertRaisesRegex(ValueError, "Actions API 403 forbidden") as ctx:
            delivery.evaluate_review_state(pr_view(), [{"finding_id": "f-1"}], [], kind="implementation", pending_on_missing=True)
        self.assertNotIsInstance(ctx.exception, Pending)
        with self.assertRaises(TypeError):
            delivery.review_gate().await_review_evidence(42, HEAD_A, promote=False)
        with self.assertRaisesRegex(ValueError, "pinned expected base SHA"):
            delivery.review_gate().await_review_evidence(42, HEAD_A, promote=False, expected_base="not-a-sha")

    def enforces_final_prepush_fallback_veto_and_propagates_stale_base_errors(self):
        reads = {"c": 0}

        def read_t(_n):
            reads["c"] += 1
            return _threads(blocking=[{"id": "PRRT_late"}]) if reads["c"] >= 3 else _threads([{"finding_id": "f-1"}])

        forge = StubForge(comments_fn=lambda _p: [], runs={})
        _, delivery = make_delivery(forge, threads_fn=read_t)
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            delivery.review_gate().check_admissibility(
                GateIntent.VERIFY_POST_PUSH,
                expected_head=HEAD_A,
                pre_push_verified_bot_ids=frozenset({"f-1"}),
            )

        run_calls = {"n": 0}
        forge_e = StubForge(comments_fn=lambda _p: [_open(850, base=OLD_BASE)], runs={850: review_run(42, base=OLD_BASE)})
        orig_api = forge_e.api

        def err_api(endpoint):
            if endpoint.startswith("actions/runs/"):
                run_calls["n"] += 1
                if run_calls["n"] >= 2:
                    raise ValueError("Actions API 500 error")
            return orig_api(endpoint)

        forge_e.api = err_api
        ctrl_e, delivery_e = make_delivery(forge_e, base=NEW_BASE, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        _ancestry_ok(ctrl_e)
        with self.assertRaisesRegex(ValueError, "Actions API 500 error"):
            delivery_e.review_gate().check_admissibility(GateIntent.ADOPT_EXISTING_PR)

    def preserves_draft_promotion_and_rescores_after_main_refresh_without_revision(self):
        class FakeQuality:
            def __init__(self):
                self.score_heads = []

            def gate(self):
                pass

            def score(self, _issue):
                self.score_heads.append(ctrl.state["head"])
                if len(self.score_heads) == 1:
                    raise RevisionNeeded(["stale-head finding"])

            def handoff(self):
                pass

        pr_state = {"isDraft": True, "base": OLD_BASE}
        forge = StubForge(comments_fn=lambda _p: [], runs={})
        ctrl, delivery = make_delivery(
            forge,
            view_fn=lambda n: pr_view(n, head=ctrl.state["head"], base=pr_state["base"], is_draft=pr_state["isDraft"]),
            threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        _ancestry_ok(ctrl)
        quality = FakeQuality()
        ctrl.quality = lambda: quality
        ctrl.git = lambda *a, **kw: (
            f"{NEW_BASE}\trefs/heads/main" if a[:2] == ("ls-remote", "origin")
            else NEW_BASE if a == ("rev-parse", "origin/main")
            else f"{ctrl.state['head']}\trefs/heads/{ctrl.state['branch']}" if a[:2] == ("ls-remote", "--heads")
            else ""
        )
        events = []
        delivery._apply_main_refresh = lambda stale_base=None, kind=None, *, checkpoint_stage=None: (
            events.append(f"refresh:{stale_base}"), ctrl.state.__setitem__("head", HEAD_2), pr_state.__setitem__("base", NEW_BASE), NEW_BASE)[3]
        delivery.push = lambda _b, kind=None, *, checkpoint_stage=None: None
        real_await = delivery.review_gate().await_review_evidence

        def spy_await(pr_num, expected_head, *, promote, expected_base):
            events.append(f"await:promote={promote}:head={expected_head}:base={expected_base}")
            if expected_base == OLD_BASE:
                return real_await(pr_num, expected_head, promote=promote, expected_base=expected_base)
            if promote:
                pr_state["isDraft"] = False
            return frozenset({"f-1"})

        delivery.review_gate().await_review_evidence = spy_await
        self.assertTrue(delivery.quality(branch=ctrl.state["branch"], kind="implementation"))
        self.assertEqual(ctrl.workers, [])
        self.assertEqual(ctrl.state["attempts"]["revision"], 0)
        self.assertFalse(pr_state["isDraft"])
        self.assertEqual(quality.score_heads, [HEAD_A, HEAD_2])
        self.assertEqual(events, [
            f"await:promote=True:head={HEAD_A}:base={OLD_BASE}",
            f"refresh:{OLD_BASE}",
            f"await:promote=True:head={HEAD_2}:base={NEW_BASE}",
        ])

    def reuses_unpublished_local_refresh_checkpoint_without_double_charge(self):
        class FakeQuality:
            def gate(self):
                pass

        forge = StubForge(comments_fn=lambda _p: [], runs={})
        ctrl, delivery = make_delivery(forge, threads_fn=lambda _n: _threads())
        _ancestry_ok(ctrl, head_has_main=True)
        ctrl.quality = FakeQuality
        ctrl.git = lambda *a, **kw: (
            NEW_BASE if a == ("rev-parse", "origin/main")
            else HEAD_A if a == ("rev-parse", "HEAD")
            else f"{OLD_BASE}\trefs/heads/{ctrl.state['branch']}" if a[:2] == ("ls-remote", "--heads")
            else ""
        )
        verified_invariants = []
        delivery._verify_refresh_invariants = lambda kind, _cd, _hc: verified_invariants.append(kind)
        pushes = []
        delivery.push = lambda br, kind=None, *, checkpoint_stage=None: pushes.append((br, kind))
        delivery.review_gate().await_review_evidence = mock.Mock(return_value=frozenset())

        # Without pending_refresh_head, the shortcut must NOT skip _apply_main_refresh.
        delivery._apply_main_refresh = mock.Mock(return_value=NEW_BASE)
        delivery.refresh_stale_base_pr("feat/issue-42-demo", 42, OLD_BASE)
        delivery._apply_main_refresh.assert_called_once()

        # With matching _pending_refresh_head, reuse the checkpoint, re-verify invariants, and clear marker.
        delivery._pending_refresh_head = HEAD_A
        pushes.clear()
        delivery._apply_main_refresh = mock.Mock(side_effect=AssertionError("must not charge second refresh"))
        delivery.refresh_stale_base_pr("feat/issue-42-demo", 42, OLD_BASE)
        self.assertEqual(pushes, [("feat/issue-42-demo", "implementation")])
        self.assertEqual(verified_invariants, ["implementation"])
        self.assertIsNone(delivery._pending_refresh_head)
        delivery._apply_main_refresh.assert_not_called()


def load_tests(_loader, _tests, _pattern):
    return unittest.TestSuite(DeliveryRaceTests(name) for name in (
        "waits_through_in_progress_review_run_on_promoted_draft_and_admits_postpush_pending",
        "rejects_human_veto_arriving_during_promoted_draft_review_verification",
        "rejects_promoted_draft_review_evidence_completed_after_wait_deadline",
        "rejects_maintainer_veto_arriving_during_completed_review_evidence_lookup",
        "classifies_active_droid_review_marker_as_pending_and_admits_postpush_verified_threads",
        "adopts_ready_pr_with_verified_stale_base_bot_threads_for_main_refresh_without_authorizing_worker",
        "rejects_draft_promotion_when_maintainer_veto_arrives_during_evidence_lookup",
        "enforces_promoted_draft_wait_deadline_transport_timeout_and_main_movement",
        "refreshes_stale_base_pr_with_bot_findings_before_scorer_revision_and_delivers",
        "rechecks_review_evidence_after_live_refresh_before_prepush_fallback",
        "recovers_promoted_draft_after_main_movement_in_scorer_and_partial_handoff",
        "preserves_stale_base_retry_signal_when_main_advances_during_final_review_read",
        "propagates_terminal_review_verification_and_actions_errors_through_revision_and_wait",
        "enforces_final_prepush_fallback_veto_and_propagates_stale_base_errors",
        "preserves_draft_promotion_and_rescores_after_main_refresh_without_revision",
        "reuses_unpublished_local_refresh_checkpoint_without_double_charge"))
