"""Unit tests for Slice 3 read-only PR thread audit and Droid-review revision loop."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import factorylib.delivery as delivery_mod  # noqa: E402
import factorylib.review_gate as review_gate_mod  # noqa: E402
from factorylib.delivery import ReviewRevisionNeeded  # noqa: E402
from factorylib.review_gate import GateIntent  # noqa: E402
from factorylib.process import BudgetExhausted, Cancelled  # noqa: E402
from factory_delivery_helpers import (  # noqa: E402
    BASE_B, HEAD_A, StubForge, droid_jobs, make_delivery, pr_view, review_run, summary_comment,
)


def _clean(run_id):
    return summary_comment(run_id, [{"id": "f-1", "sev": "P2", "state": "resolved"}])


def _open(run_id, fid="f-1"):
    finding = {"id": fid, "title": "Fix README", "severity": "P2",
               "path": "README.md", "line": 1, "body": "Fix it.", "state": "open"}
    return summary_comment(run_id, [{"id": fid, "sev": "P2", "state": "open", "finding": finding}],
                           security_line="Security review: 1 finding.")


def _threads(bot=(), blocking=(), decision="REVIEW_REQUIRED"):
    return (HEAD_A, {"reviewDecision": decision}, list(bot), list(blocking))


class DeliveryReviewLoopTests(unittest.TestCase):
    def enforces_external_wait_deadline_before_review_revision(self):
        ctrl, delivery = make_delivery(StubForge(), wait_seconds=10)
        ticks = iter([100.0, 111.0])
        delivery.checks = lambda _pr, kind=None, deadline=None: (
            "revise", ReviewRevisionNeeded(["[P2] (f-1) README.md:1 Fix"], deadline=deadline))
        with mock.patch.object(delivery_mod.time, "monotonic", side_effect=lambda: next(ticks)):
            with self.assertRaisesRegex(ValueError, "external wait budget exhausted"):
                delivery.wait(42, kind="implementation")
        self.assertEqual(ctrl.saves, [])

    def propagates_cancellation_and_budget_exhaustion_during_resume_review_readback(self):
        for exc_cls in (Cancelled, BudgetExhausted):
            with self.subTest(exc=exc_cls.__name__):
                _, delivery = make_delivery(StubForge(), threads_fn=lambda _n: ({}, {}, [], []))
                with mock.patch.object(review_gate_mod, "completed_review_details", side_effect=exc_cls("stop")):
                    with self.assertRaises(exc_cls):
                        delivery.open_review_revision(pr_view())

    def verifies_published_review_even_when_bot_threads_are_empty(self):
        forge = StubForge(comments_fn=lambda _p: [summary_comment(779, [])],
                          runs={779: review_run(42, conclusion="failure")})
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "failed verification"):
            delivery.review_gate().check_admissibility(GateIntent.VERIFY_EXACT_HEAD, expected_head=HEAD_A)

    def skips_droid_review_revision_without_charging_budget_when_findings_cleared_on_same_head(self):
        forge = StubForge(comments_fn=lambda _p: [_clean(830)], runs={830: review_run(42)})
        ctrl, delivery = make_delivery(forge, threads_fn=lambda _n: _threads())
        self.assertFalse(delivery.revise_implementation(ReviewRevisionNeeded(["stale"]), source="droid-review"))
        self.assertEqual((ctrl.consumed, ctrl.workers), ([], []))

    def rejects_droid_revision_when_findings_clear_or_pr_closes_during_checkpoint_publication(self):
        for scenario in ("cleared", "closed"):
            with self.subTest(scenario=scenario):
                pub = {"done": False}
                forge = StubForge(
                    comments_fn=lambda _p: [_clean(901)] if scenario == "cleared" and pub["done"] else [_open(900)],
                    runs={900: review_run(42), 901: review_run(42)})
                ctrl, delivery = make_delivery(
                    forge,
                    prs_fn=lambda _b: [] if scenario == "closed" and pub["done"] else [{"number": 42, "state": "OPEN", "isDraft": False}],
                    threads_fn=lambda _n: _threads() if scenario == "cleared" and pub["done"] else _threads([{"finding_id": "f-1"}]))
                ctrl.publish = lambda: (pub.__setitem__("done", True), setattr(ctrl, "publishes", ctrl.publishes + 1))
                if scenario == "cleared":
                    self.assertFalse(delivery.revise_implementation(ReviewRevisionNeeded(["stale"]), source="droid-review"))
                    self.assertEqual(ctrl.state["attempts"]["revision"], 0)
                else:
                    with self.assertRaisesRegex(ValueError, "PR target, head, or draft state changed"):
                        delivery.revise_implementation(ReviewRevisionNeeded(["stale"]), source="droid-review")
                self.assertEqual(ctrl.workers, [])

    def rejects_scorer_revision_when_open_pr_closes_during_checkpoint_publication(self):
        pub = {"done": False}
        forge = StubForge(comments_fn=lambda _p: [_open(905)], runs={905: review_run(42)})
        ctrl, delivery = make_delivery(
            forge,
            prs_fn=lambda _b: [] if pub["done"] else [{"number": 42, "state": "OPEN", "isDraft": False}],
            threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        ctrl.publish = lambda: pub.__setitem__("done", True)
        with self.assertRaisesRegex(ValueError, "PR target, head, or draft state changed"):
            delivery.revise_implementation(ReviewRevisionNeeded(["scorer finding"]), source="scorers")
        self.assertEqual(ctrl.state["attempts"]["revision"], 0)
        self.assertEqual(ctrl.workers, [])

    def rolls_back_revision_attempt_when_deadline_expires_before_worker_launch(self):
        forge = StubForge(comments_fn=lambda _p: [_open(930)], runs={930: review_run(42)})
        ctrl, delivery = make_delivery(forge, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}]))
        ctrl.publish = lambda: setattr(forge, "expired", True)
        ticks = iter([100.0] * 30)
        with mock.patch.object(delivery_mod.time, "monotonic", side_effect=lambda: 200.0 if getattr(forge, "expired", False) else next(ticks)):
            with self.assertRaisesRegex(ValueError, "external wait budget exhausted"):
                delivery.revise_implementation(ReviewRevisionNeeded(["stale"]), source="droid-review", deadline=150.0)
        self.assertEqual(ctrl.state["attempts"]["revision"], 0)
        self.assertEqual(ctrl.workers, [])

    def preserves_wait_deadline_when_review_revision_is_noop_in_merge(self):
        class FakeQuality:
            def handoff(self):
                pass

        seen = []
        ctrl, delivery = make_delivery(StubForge())
        ctrl.quality = FakeQuality

        def fake_wait(_num, *, kind=None, deadline=None):
            seen.append(deadline)
            raise ReviewRevisionNeeded(["[P2] (f-1) README.md:1 Fix"], deadline=123.0) if len(seen) == 1 else ValueError("stop")

        with (mock.patch.object(delivery, "refresh", return_value=False),
              mock.patch.object(delivery, "wait", side_effect=fake_wait),
              mock.patch.object(delivery, "apply_review_revision", return_value=False)):
            with self.assertRaisesRegex(ValueError, "stop"):
                delivery.merge("feat/issue-42-demo", {"number": 42, "state": "OPEN"}, "delivery_pr", "implementation")
        self.assertEqual(seen, [None, 123.0])

    def rechecks_trusted_summary_freshness_in_open_droid_review_revision(self):
        calls = {"n": 0}

        def comments_fn(_p):
            calls["n"] += 1
            return [_open(910)] if calls["n"] == 1 else [_clean(911)]

        forge = StubForge(comments_fn=comments_fn, runs={910: review_run(42), 911: review_run(42)})
        _, delivery = make_delivery(forge, threads_fn=lambda _n: _threads([{"finding_id": "f-1"}] if calls["n"] == 1 else []))
        self.assertIsNone(delivery.open_review_revision(pr_view()))

    def rejects_late_maintainer_veto_arriving_during_final_open_droid_review_verification(self):
        cases = (
            ("human-thread", "review threads are unresolved", _threads(blocking=[{"id": "PRRT_late"}])),
            ("changes-requested", "PR has requested changes", _threads([{"finding_id": "f-1"}], decision="CHANGES_REQUESTED")),
            ("unknown-bot-thread", "review threads are unresolved", _threads([{"finding_id": "f-unknown"}])),
        )
        for veto, expected_err, late_threads in cases:
            with self.subTest(veto=veto):
                lookups = {"n": 0}

                def jobs_fn(_r, _a):
                    lookups["n"] += 1
                    return droid_jobs()

                forge = StubForge(comments_fn=lambda _p: [_open(920)], runs={920: review_run(42)}, jobs_fn=jobs_fn)
                ctrl, delivery = make_delivery(
                    forge, threads_fn=lambda _n: late_threads if lookups["n"] >= 6 else _threads([{"finding_id": "f-1"}]))
                with self.assertRaisesRegex(ValueError, expected_err):
                    delivery.revise_implementation(ReviewRevisionNeeded(["stale"]), source="droid-review")
                self.assertEqual(ctrl.workers, [])

    def rejects_late_human_reply_on_bot_resolved_thread_before_merge(self):
        class FakeQuality:
            def handoff(self):
                pass

        forge = StubForge(read_fn=lambda *_a: {
            "headRefOid": HEAD_A, "baseRefName": "main", "baseRefOid": BASE_B, "isDraft": False,
            "state": "OPEN", "closingIssuesReferences": [], "reviewDecision": None, "mergeStateStatus": "CLEAN"})
        ctrl, delivery = make_delivery(
            forge, threads_fn=lambda _n: _threads(blocking=[{"id": "PRRT_bot_late_human", "isResolved": True}], decision=None))
        ctrl.quality = FakeQuality
        with (mock.patch.object(delivery, "refresh", return_value=False),
              mock.patch.object(delivery, "wait", return_value=(BASE_B, False)),
              mock.patch.object(delivery, "atomic_merge") as atomic_mock):
            with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
                delivery.merge("feat/issue-42-demo", {"number": 42, "state": "OPEN"}, "delivery_pr", "implementation")
        self.assertNotIn("verified", ctrl.state)
        atomic_mock.assert_not_called()

    def routes_unaddressed_lean_review_findings_on_implementation_pr_only(self):
        lean_finding = {
            "author_association": "OWNER",
            "body": (
                f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=findings -->\n"
                "- Fix missing validation\nVerdict: FINDINGS"
            ),
            "user": {"login": "LesserLasagna"},
            "html_url": "https://example.test/lean",
        }
        forge = StubForge(comments_fn=lambda _p: [lean_finding])
        _ctrl, delivery = make_delivery(forge, threads_fn=lambda _n: _threads())
        outcome = delivery.evaluate_review_state(pr_view(), [], [], kind="implementation", pending_on_missing=False)
        self.assertEqual(outcome[0], "revise")
        self.assertEqual(outcome[1].source, "lean-review")
        self.assertEqual(outcome[1].findings, ["Fix missing validation"])
        with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
            delivery.evaluate_review_state(pr_view(), [], [], kind="metadata", pending_on_missing=False)
        rev = delivery.open_review_revision(pr_view())
        self.assertIsNotNone(rev)
        self.assertEqual(rev.source, "lean-review")
        self.assertEqual(rev.findings, ["Fix missing validation"])

    def handles_source_drift_mixed_budget_and_late_lean_ack(self):
        lean_finding = {
            "author_association": "OWNER",
            "body": f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=findings -->\n- Fix lean\nVerdict: FINDINGS",
            "user": {"login": "LesserLasagna"},
            "html_url": "https://example.test/lean",
        }
        lean_ack = {
            "author_association": "OWNER",
            "body": f"<!-- crust-review-addressed:v1 head={HEAD_A} -->",
            "user": {"login": "LesserLasagna"},
            "html_url": "https://example.test/ack",
        }
        # Source drift in automatic mode returns None without spending budget (Droid #10/#12)
        forge_drift = StubForge(comments_fn=lambda _p: [lean_finding])
        ctrl_d, delivery_d = make_delivery(forge_drift, threads_fn=lambda _n: _threads())
        self.assertIsNone(delivery_d.open_review_revision(pr_view(), expected_source="droid-review"))
        self.assertFalse(delivery_d.revise_implementation(ReviewRevisionNeeded(["stale"]), source="droid-review"))
        self.assertEqual(ctrl_d.state["attempts"]["revision"], 0)

        # Late lean-review ack during post-refresh lookup launches no worker (Droid #12)
        seen = {"c": 0}

        def comments_ack(_p):
            seen["c"] += 1
            return [lean_finding] if seen["c"] <= 2 else [lean_finding, lean_ack]

        forge_ack = StubForge(comments_fn=comments_ack)
        ctrl_a, delivery_a = make_delivery(forge_ack, threads_fn=lambda _n: _threads())
        self.assertIsNone(delivery_a.open_review_revision(pr_view()))
        self.assertEqual(ctrl_a.workers, [])

        # Joint feedback budget preserves complete short items from both sources (Droid #11)
        merged = review_gate_mod.merge_review_findings([f"L{i}:" + "x" * 350 for i in range(12)], [f"D{i}:fix" for i in range(3)])
        self.assertTrue(any(item.startswith("D0:fix") for item in merged))
        from factorylib.controller import Controller
        ctrl_fb = Controller.__new__(Controller)
        fb = ctrl_fb.revision_feedback(merged, handoff=True, source="lean-review")
        self.assertLessEqual(len(fb), 16384)
        self.assertIn("D0:fix", fb)
        self.assertIn("untrusted review data", fb)

        # End-to-end revise_implementation(source="lean-review") charges shared budget (Opus T2)
        forge_ok = StubForge(comments_fn=lambda _p: [lean_finding])
        ctrl_ok, delivery_ok = make_delivery(forge_ok, threads_fn=lambda _n: _threads())
        ctrl_ok.worker = lambda *_a, **_k: (ctrl_ok.workers.append(_k.get("feedback")), "ok")[1]
        ctrl_ok.adopt = lambda _w: None
        ctrl_ok.commit = lambda _m: None
        with mock.patch.object(delivery_ok, "verify_handoff_invariants"):
            self.assertTrue(delivery_ok.revise_implementation(None, source="lean-review"))
        self.assertEqual(ctrl_ok.state["attempts"]["revision"], 1)
        self.assertEqual(len(ctrl_ok.workers), 1)

    def rejects_late_maintainer_veto_during_lean_review_comments_final(self):
        lean_finding = {
            "author_association": "OWNER",
            "body": f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=findings -->\n- Fix lean\nVerdict: FINDINGS",
            "user": {"login": "LesserLasagna"},
            "html_url": "https://example.test/lean",
        }
        lean_ack = {
            "author_association": "OWNER",
            "body": f"<!-- crust-review-addressed:v1 head={HEAD_A} -->",
            "user": {"login": "LesserLasagna"},
            "html_url": "https://example.test/ack",
        }
        # Late veto during comments_final read raises ValueError and launches no worker
        calls = {"threads": 0, "comments": 0}

        def comments_fn(_p):
            calls["comments"] += 1
            return [lean_finding]

        def threads_fn(_n):
            calls["threads"] += 1
            decision = "CHANGES_REQUESTED" if calls["comments"] >= 3 else None
            return _threads(decision=decision)

        forge = StubForge(comments_fn=comments_fn)
        ctrl, delivery = make_delivery(forge, threads_fn=threads_fn)
        with self.assertRaisesRegex(ValueError, "requested changes"):
            delivery.open_review_revision(pr_view())
        self.assertEqual(ctrl.workers, [])

        # Late ack arriving during the final live PR refresh returns None without launching a worker (Droid b94ab33 #3)
        ack_calls = {"comments": 0}

        def comments_late_ack(_p):
            ack_calls["comments"] += 1
            return [lean_finding] if ack_calls["comments"] <= 2 else [lean_finding, lean_ack]

        ctrl_ack, delivery_ack = make_delivery(StubForge(comments_fn=comments_late_ack), threads_fn=lambda _n: _threads())
        self.assertIsNone(delivery_ack.open_review_revision(pr_view()))
        self.assertEqual(ctrl_ack.workers, [])

        # Late veto even when lean review is already acked still raises ValueError (Opus #2)
        veto_calls = {"comments": 0}

        def comments_acked(_p):
            veto_calls["comments"] += 1
            return [lean_finding] if veto_calls["comments"] <= 2 else [lean_finding, lean_ack]

        def threads_veto(_n):
            return _threads(decision="CHANGES_REQUESTED" if veto_calls["comments"] >= 3 else None)

        ctrl_v, delivery_v = make_delivery(StubForge(comments_fn=comments_acked), threads_fn=threads_veto)
        with self.assertRaisesRegex(ValueError, "requested changes"):
            delivery_v.open_review_revision(pr_view())
        self.assertEqual(ctrl_v.workers, [])

        # Review-evidence drift between authenticated snapshot and confirm read defers revision (Droid 2879af4 #3 / 8d56141 #2 / #5)
        drift_calls = {"comments": 0}
        extra_note = {"author_association": "OWNER", "body": f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=findings -->\n- Extra\nVerdict: FINDINGS", "user": {"login": "LesserLasagna"}, "html_url": "https://example.test/n"}

        def comments_drift(_p):
            drift_calls["comments"] += 1
            return [lean_finding] if drift_calls["comments"] <= 2 else [lean_finding, extra_note]

        ctrl_dr, delivery_dr = make_delivery(StubForge(comments_fn=comments_drift), threads_fn=lambda _n: _threads())
        with self.assertRaisesRegex(ValueError, "comments changed"):
            delivery_dr.open_review_revision(pr_view())
        self.assertEqual(ctrl_dr.workers, [])

    def routes_merge_review_revision_with_original_source(self):
        class FakeQuality:
            def handoff(self):
                pass

        seen_sources = []
        ctrl, delivery = make_delivery(StubForge())
        ctrl.quality = FakeQuality

        def fake_wait(_num, *, kind=None, deadline=None):
            if not seen_sources:
                raise ReviewRevisionNeeded(["Fix validation"], source="lean-review", deadline=55.0)
            raise ValueError("stop")

        def fake_apply(*, source="droid-review", expected_pr_number=None, deadline=None):
            seen_sources.append((source, expected_pr_number, deadline))
            return True

        with (mock.patch.object(delivery, "refresh", return_value=False),
              mock.patch.object(delivery, "wait", side_effect=fake_wait),
              mock.patch.object(delivery, "apply_review_revision", side_effect=fake_apply)):
            with self.assertRaisesRegex(ValueError, "stop"):
                delivery.merge("feat/issue-42-demo", {"number": 42, "state": "OPEN"}, "delivery_pr", "implementation")
        self.assertEqual(seen_sources, [("lean-review", 42, 55.0)])


def load_tests(_loader, _tests, _pattern):
    return unittest.TestSuite(DeliveryReviewLoopTests(name) for name in (
        "enforces_external_wait_deadline_before_review_revision",
        "propagates_cancellation_and_budget_exhaustion_during_resume_review_readback",
        "verifies_published_review_even_when_bot_threads_are_empty",
        "skips_droid_review_revision_without_charging_budget_when_findings_cleared_on_same_head",
        "rejects_droid_revision_when_findings_clear_or_pr_closes_during_checkpoint_publication",
        "rejects_scorer_revision_when_open_pr_closes_during_checkpoint_publication",
        "rechecks_trusted_summary_freshness_in_open_droid_review_revision",
        "rejects_late_maintainer_veto_arriving_during_final_open_droid_review_verification",
        "rejects_late_human_reply_on_bot_resolved_thread_before_merge",
        "rolls_back_revision_attempt_when_deadline_expires_before_worker_launch",
        "preserves_wait_deadline_when_review_revision_is_noop_in_merge",
        "routes_unaddressed_lean_review_findings_on_implementation_pr_only",
        "handles_source_drift_mixed_budget_and_late_lean_ack",
        "rejects_late_maintainer_veto_during_lean_review_comments_final",
        "routes_merge_review_revision_with_original_source"))
