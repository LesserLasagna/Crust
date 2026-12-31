"""Unit tests for factorylib.forge review-evidence verification and bounded timeouts."""

import json
from pathlib import Path
import subprocess
import sys
import time
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from factorylib.forge import (
    Forge,
    ReviewEvidenceMissing,
    ReviewEvidencePending,
    completed_review_details,
    open_review_findings,
    review_finding_states,
)


_HEAD = "a" * 40
_BASE = "b" * 40


def _make_run(rid, *, attempt=1, status="completed", conclusion="success",
              started_at=None, head=_HEAD, base=_BASE, pr_num=42,
              path=".github/workflows/droid-review.yml"):
    run = {
        "id": rid,
        "run_attempt": attempt,
        "status": status,
        "conclusion": conclusion,
        "event": "pull_request",
        "head_sha": head,
        "path": path,
        "pull_requests": [{"number": pr_num, "base": {"ref": "main", "sha": base}}],
    }
    if started_at is not None:
        run["run_started_at"] = started_at
    return run


def _make_comment(rid, attempt=1, *, head=_HEAD, reviewed_base=_BASE, findings=None,
                  skipped=False, active=False, author="github-actions[bot]"):
    state_json = json.dumps({
        "head": head,
        "securityReviewedHead": head,
        "securityReviewedBase": reviewed_base,
        "findings": [] if findings is None else findings,
    })
    active_line = f"<!-- droid-review-active:v1 head={head} run={rid} attempt={attempt} -->\n" if active else ""
    visible = "## Review skipped\n" if skipped else "Security review: no findings.\n"
    return {
        "user": {"login": author},
        "body": (
            "<!-- droid-review-summary:v1 -->\n"
            f"{active_line}"
            f"<!-- droid-review-completed:v1 head={head} run={rid} attempt={attempt} -->\n"
            f"<!-- droid-review-state:v1 {state_json} -->\n"
            f"{visible}"
        ),
    }


def _make_jobs(droid_conclusion="success"):
    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": droid_conclusion},
    ]}]}


class _StubForge:
    def __init__(self, runs_by_id, listed_runs=(), *, jobs_by_key=None,
                 default_jobs=None, workflow="same-workflow"):
        self._runs = runs_by_id
        self._listed = list(listed_runs)
        self._jobs = {} if jobs_by_key is None else jobs_by_key
        self._default_jobs = _make_jobs("success") if default_jobs is None else default_jobs
        self._workflow = workflow

    def api(self, endpoint):
        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
            return {"total_count": len(self._listed), "workflow_runs": self._listed}
        if "/attempts/" in endpoint and "/jobs?" in endpoint:
            parts = endpoint.split("/")
            return self._jobs.get((int(parts[2]), int(parts[4])), self._default_jobs)
        if endpoint.startswith("actions/runs/"):
            return self._runs[int(endpoint.split("/")[2])]
        raise AssertionError(f"unexpected endpoint: {endpoint}")

    def file(self, _path, ref="main"):
        return self._workflow


class FactoryForgeTests(unittest.TestCase):

    def rejects_blockquote_skip_banner_with_previous_review_history(self):
        head = "a" * 40
        base = "b" * 40
        state_json = json.dumps({"head": head, "base": base, "securityReviewedHead": head, "securityReviewedBase": base, "findings": []})

        class FakeForge:
            def api(self, endpoint):
                if endpoint == "actions/runs/101":
                    return {
                        "id": 101,
                        "run_attempt": 1,
                        "status": "completed",
                        "conclusion": "success",
                        "event": "pull_request",
                        "head_sha": head,
                        "path": ".github/workflows/droid-review.yml",
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"skipped comment must not fetch jobs or unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "workflow"

        for banner in (
            "> **Review skipped:** PR is unchanged.",
            "**Review skipped**: rate limit reached.",
            "### Review skipped",
        ):
            with self.subTest(banner=banner):
                comments = [{
                    "user": {"login": "github-actions[bot]"},
                    "body": (
                        f"<!-- droid-review-summary:v1 -->\n"
                        f"<!-- droid-review-completed:v1 head={head} run=101 attempt=1 -->\n"
                        f"<!-- droid-review-state:v1 {state_json} -->\n"
                        f"{banner}\n\n"
                        "## Previous review\n"
                        "Security review: no findings.\n"
                    ),
                }]
                with self.assertRaises(ReviewEvidenceMissing):
                    completed_review_details(FakeForge(), comments, head, 42, "main", base)


    def parses_top_level_active_markers_and_enforces_session_precedence(self):
        from factorylib.forge import ReviewEvidencePending, completed_review_details
        head = "a" * 40
        older_head = "9" * 40
        base = "b" * 40
        embedded_example_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                "```markdown\n"
                f"<!-- droid-review-active:v1 head={older_head} run=800 -->\n"
                "```\n"
                f"<!-- droid-review-active:v1 head={head} run=830 -->\n"
                "Reviewing current head...\n"
            ),
        }
        old_completed_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"id": "f-1", "sev": "P2", "state": "open"}],
        })
        old_completed_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=820 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {old_completed_state} -->\n"
                "Security review: 1 finding.\n"
            ),
        }
        newer_active_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-active:v1 head={head} run=830 attempt=1 -->\n"
                "Rerunning review...\n"
            ),
        }
        same_session_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-active:v1 head={head} run=820 attempt=1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=820 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {old_completed_state} -->\n"
                "Security review: 1 finding.\n"
            ),
        }

        class FakeForge:
            def __init__(self, run830_status="in_progress", run830_conclusion=None):
                self.run830_status = run830_status
                self.run830_conclusion = run830_conclusion

            def api(self, endpoint):
                if endpoint == "actions/runs/820":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/820/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint == "actions/runs/830":
                    return {
                        "status": self.run830_status, "conclusion": self.run830_conclusion,
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        # Embedded fenced older-head marker does not shadow real top-level current-head active marker.
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge(), [embedded_example_comment], head, 42, "main", base,
                require_resolved=False,
            )
        # Newer active session takes precedence over older completed summary in either API order.
        for ordered in (
            [old_completed_comment, newer_active_comment],
            [newer_active_comment, old_completed_comment],
        ):
            with self.subTest(case="pending", order=ordered[0]["body"][:40]):
                with self.assertRaises(ReviewEvidencePending):
                    completed_review_details(
                        FakeForge("in_progress", None), ordered, head, 42, "main", base,
                        require_resolved=False,
                    )
            with self.subTest(case="failed", order=ordered[0]["body"][:40]):
                with self.assertRaisesRegex(ValueError, "failed verification"):
                    completed_review_details(
                        FakeForge("completed", "failure"), ordered, head, 42, "main", base,
                        require_resolved=False,
                    )
        # Same-session active + completed markers for a completed/success run return completed details.
        run_id, state_obj, is_resolved = completed_review_details(
            FakeForge(), [same_session_comment], head, 42, "main", base,
            require_resolved=False,
        )
        self.assertEqual(run_id, 820)
        self.assertEqual(state_obj["findings"][0]["id"], "f-1")
        self.assertFalse(is_resolved)


    def enforces_newer_invalid_review_precedence_reruns_and_explicit_ancestry_verifier(self):
        from factorylib.forge import ReviewEvidencePending, completed_review_details
        head = "a" * 40
        base = "b" * 40
        clean_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [],
        })
        invalid_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"id": "f-bad", "sev": "P99", "state": "open"}],
        })
        older_clean_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=820 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        newer_invalid_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=830 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {invalid_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        newer_missing_security_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=830 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Review summary without security receipt.\n"
            ),
        }
        active_attempt1_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-active:v1 head={head} run=840 attempt=1 -->\n"
                "Reviewing...\n"
            ),
        }

        class FakeForge:
            def __init__(self, run820_attempt=1, run820_status="completed", run820_conclusion="success"):
                self.run820_attempt = run820_attempt
                self.run820_status = run820_status
                self.run820_conclusion = run820_conclusion

            def api(self, endpoint):
                if endpoint == "actions/runs/820":
                    return {
                        "status": self.run820_status, "conclusion": self.run820_conclusion,
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": self.run820_attempt,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint in ("actions/runs/820/attempts/1/jobs?per_page=100", "actions/runs/830/attempts/1/jobs?per_page=100"):
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint == "actions/runs/830":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/840":
                    return {
                        "status": "in_progress", "conclusion": None,
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 2,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        # 1. Newer invalid review completion (invalid findings or missing security receipt) vetoes older clean review.
        for bad_comment in (newer_invalid_comment, newer_missing_security_comment):
            for ordered in ([older_clean_comment, bad_comment], [bad_comment, older_clean_comment]):
                with self.assertRaisesRegex(ValueError, "failed verification"):
                    completed_review_details(
                        FakeForge(), ordered, head, 42, "main", base, require_resolved=False,
                    )

        # 2. Active marker at attempt 1 while run is live at rerun attempt 2 stays ReviewEvidencePending.
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge(), [active_attempt1_comment], head, 42, "main", base, require_resolved=False,
            )

        # 3. Completed marker at attempt 1 while run is live at rerun attempt 2 stays ReviewEvidencePending.
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge(run820_attempt=2, run820_status="in_progress", run820_conclusion=None),
                [older_clean_comment], head, 42, "main", base, require_resolved=False,
            )

        # 4. Non-callable ancestry verifier fails closed; omitted verifier ignores stale-base receipt.
        with self.assertRaisesRegex(ValueError, "trusted ancestry verifier"):
            completed_review_details(
                FakeForge(), [older_clean_comment], head, 42, "main", base,
                require_resolved=False, is_trusted_ancestor="not-callable",
            )
        run_id, _, is_resolved = completed_review_details(
            FakeForge(), [older_clean_comment], head, 42, "main", base,
            require_resolved=False,
        )
        self.assertEqual((run_id, is_resolved), (820, True))


    def authenticates_incomplete_completions_and_preserves_session_precedence(self):
        from factorylib.forge import ReviewEvidenceMissing, ReviewEvidencePending, completed_review_details
        head = "a" * 40
        base = "b" * 40
        clean_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [],
        })
        older_clean = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=940 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        missing_state_trusted = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=950 attempt=1 -->\n"
                "Security review: no findings.\n"
            ),
        }
        malformed_state_trusted = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=950 attempt=1 -->\n"
                "<!-- droid-review-state:v1 {not-json} -->\n"
                "Security review: no findings.\n"
            ),
        }
        missing_state_untrusted = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=960 attempt=1 -->\n"
                "Security review: no findings.\n"
            ),
        }

        class FakeForge:
            def api(self, endpoint):
                if endpoint in ("actions/runs/940", "actions/runs/950"):
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/960":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/other.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 999, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/940/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        # 1. Lone trusted completion missing/malformed state receipt fails closed (never ReviewEvidenceMissing).
        for incomplete in (missing_state_trusted, malformed_state_trusted):
            with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                completed_review_details(FakeForge(), [incomplete], head, 42, "main", base, require_resolved=False)
            self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 2. Newer trusted incomplete completion overrides older clean session in either order.
        for incomplete in (missing_state_trusted, malformed_state_trusted):
            for ordered in ([older_clean, incomplete], [incomplete, older_clean]):
                with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                    completed_review_details(FakeForge(), ordered, head, 42, "main", base, require_resolved=False)
                self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 3. Unrelated untrusted completion missing state receipt is ignored alone and cannot poison older clean run.
        with self.assertRaises(ReviewEvidenceMissing):
            completed_review_details(FakeForge(), [missing_state_untrusted], head, 42, "main", base, require_resolved=False)
        run_id, _, is_resolved = completed_review_details(
            FakeForge(), [older_clean, missing_state_untrusted], head, 42, "main", base, require_resolved=False,
        )
        self.assertEqual(run_id, 940)
        self.assertTrue(is_resolved)


    def verifies_unpublished_runs_mismatched_base_receipts_and_mid_check_reruns(self):
        from factorylib.forge import ReviewEvidenceMissing, ReviewEvidencePending, completed_review_details
        head = "a" * 40
        base = "b" * 40
        other_base = "c" * 40
        clean_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [],
        })
        mismatched_base_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": other_base,
            "findings": [],
        })
        clean_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=990 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        mismatched_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=991 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {mismatched_base_state} -->\n"
                "Security review: no findings.\n"
            ),
        }

        # 1. Unpublished queued/in_progress replacement workflow run overrides older clean summary.
        class DiscoveryForge:
            def __init__(self, listed_runs, total_count=None):
                self.listed_runs = listed_runs
                self.total_count = len(listed_runs) if total_count is None else total_count

            def api(self, endpoint):
                if endpoint == "actions/runs/990":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/990/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint == f"actions/workflows/droid-review.yml/runs?head_sha={head}&event=pull_request&per_page=100":
                    return {"total_count": self.total_count, "workflow_runs": self.listed_runs}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        unpublished_pending = {
            "id": 995, "status": "queued", "conclusion": None,
            "event": "pull_request", "head_sha": head,
            "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
            "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
        }
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                DiscoveryForge([unpublished_pending]), [clean_comment], head, 42, "main", base,
                require_resolved=False,
            )

        unpublished_failed = dict(unpublished_pending, status="completed", conclusion="failure")
        with self.assertRaisesRegex(ValueError, "failed verification") as fail_ctx:
            completed_review_details(
                DiscoveryForge([unpublished_failed]), [clean_comment], head, 42, "main", base,
                require_resolved=False,
            )
        self.assertNotIsInstance(fail_ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        with self.assertRaisesRegex(ValueError, "exceeds its bound"):
            completed_review_details(
                DiscoveryForge([unpublished_pending], total_count=5), [clean_comment], head, 42, "main", base,
                require_resolved=False,
            )

        # 2. Current-base run carrying a conflicting securityReviewedBase receipt fails verification.
        class MismatchedReceiptForge:
            def api(self, endpoint):
                if endpoint == "actions/runs/991":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == f"actions/workflows/droid-review.yml/runs?head_sha={head}&event=pull_request&per_page=100":
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        for allow_stale in (False, True):
            with self.subTest(allow_stale=allow_stale):
                with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                    completed_review_details(
                        MismatchedReceiptForge(), [mismatched_comment], head, 42, "main", base,
                        require_resolved=False,
                        is_trusted_ancestor=(lambda _a, _b: True) if allow_stale else None,
                    )
                self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 3. Rerun starting between attempt-scoped jobs read and run re-read is classified cleanly.
        for rerun_status, rerun_conclusion, expect_pending in (
            ("in_progress", None, True),
            ("completed", "failure", False),
        ):
            with self.subTest(rerun_status=rerun_status, rerun_conclusion=rerun_conclusion):
                reads = {"run": 0}

                class RerunRaceForge:
                    def api(self, endpoint):
                        if endpoint == "actions/runs/990":
                            reads["run"] += 1
                            if reads["run"] == 1:
                                return {
                                    "status": "completed", "conclusion": "success",
                                    "event": "pull_request", "head_sha": head,
                                    "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                                    "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                                }
                            return {
                                "status": rerun_status, "conclusion": rerun_conclusion,
                                "event": "pull_request", "head_sha": head,
                                "path": ".github/workflows/droid-review.yml", "run_attempt": 2,
                                "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                            }
                        if endpoint == "actions/runs/990/attempts/1/jobs?per_page=100":
                            return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                                {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                                {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                            ]}]}
                        if endpoint == f"actions/workflows/droid-review.yml/runs?head_sha={head}&event=pull_request&per_page=100":
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(f"unexpected endpoint: {endpoint}")

                    def file(self, path, ref="main"):
                        return "same-workflow"

                if expect_pending:
                    with self.assertRaises(ReviewEvidencePending):
                        completed_review_details(
                            RerunRaceForge(), [clean_comment], head, 42, "main", base,
                            require_resolved=False,
                        )
                else:
                    with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                        completed_review_details(
                            RerunRaceForge(), [clean_comment], head, 42, "main", base,
                            require_resolved=False,
                        )
                    self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))


    def treats_unobserved_newer_successful_run_as_pending_and_keeps_older_ignored(self):
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                _StubForge({10: _make_run(10)}, [_make_run(10), _make_run(11)], workflow="name: droid\n"),
                [_make_comment(10)], _HEAD, 42, "main", _BASE,
            )
        run_id, _, resolved = completed_review_details(
            _StubForge({10: _make_run(10)}, [_make_run(9), _make_run(10)], workflow="name: droid\n"),
            [_make_comment(10)], _HEAD, 42, "main", _BASE,
        )
        self.assertEqual((run_id, resolved), (10, True))
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                _StubForge({}, [_make_run(12)], workflow="name: droid\n"),
                [], _HEAD, 42, "main", _BASE,
            )
        with self.assertRaises(ValueError) as ctx:
            completed_review_details(
                _StubForge({10: _make_run(10, conclusion="failure")}, [_make_run(10, conclusion="failure")]),
                [_make_comment(10)], _HEAD, 42, "main", _BASE,
            )
        self.assertNotIsInstance(ctx.exception, ReviewEvidencePending)

    def extracts_flat_and_nested_open_review_findings(self):
        state = {
            "findings": [
                {
                    "id": "f-flat",
                    "state": "open",
                    "sev": "P1",
                    "title": "Flat title",
                    "body": "Flat body detail",
                    "path": "scripts/factorylib/forge.py",
                    "line": 158,
                },
                {
                    "state": "open",
                    "finding": {
                        "id": "f-nested",
                        "severity": "P2",
                        "title": "Nested title",
                        "body": "Nested body detail",
                        "path": "scripts/factorylib/delivery.py",
                        "line": 803,
                    },
                },
                {"id": "f-closed", "state": "resolved", "title": "Ignored"},
            ]
        }
        items = open_review_findings(state)
        self.assertEqual(len(items), 2)
        self.assertIn("[P1] (f-flat) scripts/factorylib/forge.py:158 Flat title: Flat body detail", items[0])
        self.assertIn("[P2] (f-nested) scripts/factorylib/delivery.py:803 Nested title: Nested body detail", items[1])

    def rejects_non_callable_ancestry_verifier_and_bounds_forge_deadline(self):
        head = "a" * 40
        base = "b" * 40
        with self.assertRaises(ValueError):
            completed_review_details(
                object(), [], head, 42, "main", base, is_trusted_ancestor="not-callable",
            )

        forge = Forge("LesserLasagna/Crust", execute=lambda *_a, **_kw: (0, "{}"))
        self.assertIsNone(forge._deadline)
        with forge.bounded(time.monotonic() + 2.0):
            self.assertTrue(0 < forge._effective_timeout() <= 2.0)
        self.assertIsNone(forge._deadline)
        with forge.bounded(time.monotonic() - 1.0):
            with self.assertRaisesRegex(ValueError, "external wait budget exhausted"):
                forge._effective_timeout()

    def fails_closed_on_same_session_active_tie_and_rejects_duplicate_state_markers(self):
        open_findings = [{"id": "f-1", "state": "open", "sev": "P1"}]
        tie_comment = _make_comment(50, findings=open_findings, active=True)
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(_StubForge({50: _make_run(50)}, [_make_run(50)]), [tie_comment], _HEAD, 42, "main", _BASE)
        self.assertNotIsInstance(ctx.exception, ReviewEvidencePending)

        skipped_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-active:v1 head={_HEAD} run=51 attempt=1 -->\n"
                f"<!-- droid-review-completed:v1 head={_HEAD} run=51 attempt=1 -->\n"
                "## Review skipped\n"
            ),
        }
        with self.assertRaises(ReviewEvidenceMissing):
            completed_review_details(_StubForge({51: _make_run(51)}, [_make_run(51)]), [skipped_comment], _HEAD, 42, "main", _BASE)

        open_state = json.dumps({"head": _HEAD, "securityReviewedHead": _HEAD, "securityReviewedBase": _BASE, "findings": open_findings})
        clean_state = json.dumps({"head": _HEAD, "securityReviewedHead": _HEAD, "securityReviewedBase": _BASE, "findings": []})
        injected_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={_HEAD} run=52 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {open_state} -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(_StubForge({52: _make_run(52)}, [_make_run(52)]), [injected_comment], _HEAD, 42, "main", _BASE)
        self.assertNotIsInstance(ctx.exception, ReviewEvidencePending)

    def resolves_finding_states_with_dismissed_precedence(self):
        state = {
            "findings": [
                {"id": "f-1", "state": "open"},
                {"id": "f-1", "state": "dismissed"},
                {"id": "f-1", "state": "resolved"},
                {"state": "resolved", "finding": {"id": "f-2"}},
                {"id": "f-3", "state": "open"},
                {"id": "f-4", "state": "resolved", "finding": {"title": "fallback"}},
            ]
        }
        self.assertEqual(
            review_finding_states(state),
            {"f-1": "dismissed", "f-2": "resolved", "f-3": "open", "f-4": "resolved"},
        )

    def verifies_stale_base_ancestry_gating_skipped_rerun_and_conflicting_session_payloads(self):
        head, base, old_base = _HEAD, _BASE, "c" * 40
        stale_comment = _make_comment(70, reviewed_base=old_base)
        stale_run = _make_run(70, base=old_base)
        run_id, _, is_resolved = completed_review_details(
            _StubForge({70: stale_run}, [stale_run]),
            [stale_comment], head, 42, "main", base,
            is_trusted_ancestor=lambda a, b: (a, b) == (old_base, base),
        )
        self.assertEqual((run_id, is_resolved), (70, True))
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                _StubForge({70: stale_run}, [stale_run]),
                [stale_comment], head, 42, "main", base,
                is_trusted_ancestor=lambda _a, _b: False,
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))
        with self.assertRaises(ReviewEvidenceMissing):
            completed_review_details(
                _StubForge({70: stale_run}, [stale_run]),
                [stale_comment], head, 42, "main", base,
            )
        rerun = _make_run(71, attempt=2)
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                _StubForge({71: rerun}, [rerun]),
                [_make_comment(71, attempt=1), _make_comment(71, attempt=2, skipped=True)],
                head, 42, "main", base,
            )
        self.assertNotIsInstance(ctx.exception, ReviewEvidencePending)
        run_72 = _make_run(72)
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                _StubForge({72: run_72}, [run_72]),
                [_make_comment(72, findings=[]), _make_comment(72, findings=[{"id": "f-1", "state": "open", "sev": "P1"}])],
                head, 42, "main", base, require_resolved=False,
            )
        self.assertNotIsInstance(ctx.exception, ReviewEvidencePending)

    def orders_reruns_chronologically_checks_droid_steps_and_authenticates_skips(self):
        head, base = _HEAD, _BASE
        make_run, make_comment, make_jobs, FakeForge = _make_run, _make_comment, _make_jobs, _StubForge

        # 1. Later chronological rerun (10, 2) supersedes earlier higher run ID (11, 1).
        run11_clean = make_run(11, attempt=1, started_at="2026-12-31T10:00:00Z")
        run10_pending = make_run(
            10, attempt=2, status="in_progress", conclusion=None, started_at="2026-12-31T10:05:00Z",
        )
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge({11: run11_clean, 10: run10_pending}, [run11_clean, run10_pending]),
                [make_comment(11, attempt=1)], head, 42, "main", base,
            )

        run10_failed = make_run(
            10, attempt=2, status="completed", conclusion="failure", started_at="2026-12-31T10:05:00Z",
        )
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                FakeForge({11: run11_clean, 10: run10_failed}, [run11_clean, run10_failed]),
                [make_comment(11, attempt=1)], head, 42, "main", base,
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        run10_frac = make_run(
            10, attempt=2, status="in_progress", conclusion=None, started_at="2026-12-31T10:00:00.500Z",
        )
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge({11: run11_clean, 10: run10_frac}, [run11_clean, run10_frac]),
                [make_comment(11, attempt=1)], head, 42, "main", base,
            )

        # 2. Unobserved completed/success run with skipped Droid step is ignored; succeeded step raises Pending.
        run12_skipped_step = make_run(12, attempt=1, started_at="2026-12-31T10:10:00Z")
        run_id, _, is_resolved = completed_review_details(
            FakeForge(
                {11: run11_clean, 12: run12_skipped_step},
                [run11_clean, run12_skipped_step],
                jobs_by_key={(12, 1): make_jobs("skipped")},
            ),
            [make_comment(11, attempt=1)], head, 42, "main", base,
        )
        self.assertEqual((run_id, is_resolved), (11, True))

        with self.assertRaises(ReviewEvidenceMissing):
            completed_review_details(
                FakeForge(
                    {12: run12_skipped_step},
                    [run12_skipped_step],
                    jobs_by_key={(12, 1): make_jobs("skipped")},
                ),
                [], head, 42, "main", base,
            )

        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge(
                    {11: run11_clean, 12: run12_skipped_step},
                    [run11_clean, run12_skipped_step],
                    jobs_by_key={(12, 1): make_jobs("success")},
                ),
                [make_comment(11, attempt=1)], head, 42, "main", base,
            )

        # 3a. Skipped run 11 + historical run 10 with skipped Droid steps (or older-head state) -> Missing (NOT Pending).
        run10_hist = make_run(10, attempt=1, started_at="2026-12-31T09:00:00Z")
        run11_skip = make_run(11, attempt=1, started_at="2026-12-31T09:10:00Z")
        with self.assertRaises(ReviewEvidenceMissing):
            completed_review_details(
                FakeForge(
                    {10: run10_hist, 11: run11_skip},
                    [run10_hist, run11_skip],
                    jobs_by_key={(10, 1): make_jobs("skipped")},
                ),
                [make_comment(11, attempt=1, skipped=True)], head, 42, "main", base,
            )

        older_head_state = json.dumps({
            "head": "9" * 40,
            "securityReviewedHead": "9" * 40,
            "securityReviewedBase": base,
            "findings": [],
        })
        older_state_skip_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-state:v1 {older_head_state} -->\n"
                "## Review skipped\n"
                f"<!-- droid-review-completed:v1 head={head} run=11 attempt=1 -->\n"
            ),
        }
        with self.assertRaises(ReviewEvidenceMissing):
            completed_review_details(
                FakeForge({10: run10_hist, 11: run11_skip}, [run10_hist, run11_skip]),
                [older_state_skip_comment], head, 42, "main", base,
            )

        # 3a-ii. Cross-run sticky skipped rerun retaining same-head state + succeeded prior run 10 -> terminal ValueError.
        sticky_state = json.dumps({
            "head": head,
            "securityReviewedHead": head,
            "securityReviewedBase": base,
            "findings": [],
        })
        sticky_skip_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-state:v1 {sticky_state} -->\n"
                "## Review skipped\n\n"
                "#### Previous review\n"
                "Security review: no findings.\n"
                f"<!-- droid-review-completed:v1 head={head} run=11 attempt=1 -->\n"
            ),
        }
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                FakeForge(
                    {10: run10_hist, 11: run11_skip},
                    [run10_hist, run11_skip],
                    jobs_by_key={(10, 1): make_jobs("success")},
                ),
                [sticky_skip_comment], head, 42, "main", base,
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 3a-iii. Same-run multi-attempt sticky skipped rerun (attempt 1 succeeded, attempt 2 skipped) -> terminal ValueError.
        run73_a2 = make_run(73, attempt=2, started_at="2026-12-31T09:15:00Z")
        sticky_same_run_skip = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-state:v1 {sticky_state} -->\n"
                "## Review skipped\n\n"
                "#### Previous review\n"
                "Security review: no findings.\n"
                f"<!-- droid-review-completed:v1 head={head} run=73 attempt=2 -->\n"
            ),
        }
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                FakeForge(
                    {73: run73_a2},
                    [run73_a2],
                    jobs_by_key={(73, 1): make_jobs("success")},
                ),
                [sticky_same_run_skip], head, 42, "main", base,
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 3b. Run 70 clean + run 71 attempt 1 open + run 71 attempt 2 skipped -> terminal ValueError.
        run70_clean = make_run(70, attempt=1, started_at="2026-12-31T09:00:00Z")
        run71_a2 = make_run(71, attempt=2, started_at="2026-12-31T09:10:00Z")
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                FakeForge({70: run70_clean, 71: run71_a2}, [run70_clean, run71_a2]),
                [
                    make_comment(70, attempt=1),
                    make_comment(71, attempt=1, findings=[{"id": "f-1", "state": "open", "sev": "P1"}]),
                    make_comment(71, attempt=2, skipped=True),
                ],
                head, 42, "main", base,
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 3c. Run 70 clean + run 71 skipped -> terminal ValueError (does NOT revive run 70).
        run71_skip = make_run(71, attempt=1, started_at="2026-12-31T09:10:00Z")
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                FakeForge({70: run70_clean, 71: run71_skip}, [run70_clean, run71_skip]),
                [make_comment(70, attempt=1), make_comment(71, attempt=1, skipped=True)],
                head, 42, "main", base,
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 3d. Untrusted/spoofed skipped comment cannot poison run 70 clean verdict.
        run99_spoof = make_run(99, attempt=1, started_at="2026-12-31T09:20:00Z", pr_num=999, path=".github/workflows/other.yml")
        run_id, _, is_resolved = completed_review_details(
            FakeForge({70: run70_clean, 99: run99_spoof}, [run70_clean]),
            [make_comment(70, attempt=1), make_comment(99, attempt=1, skipped=True)],
            head, 42, "main", base,
        )
        self.assertEqual((run_id, is_resolved), (70, True))

    def fails_closed_on_duplicate_completed_markers_undated_runs_malformed_jobs_and_deadline_expiry(self):
        head, base = _HEAD, _BASE
        make_run, make_comment = _make_run, _make_comment

        class FakeForge(_StubForge):
            def __init__(self, runs_by_id, listed_runs, jobs_payload=None):
                super().__init__(runs_by_id, listed_runs, default_jobs=jobs_payload)

        # 1. Duplicate distinct completed markers for head in one comment fail closed (never Pending livelock).
        state_json = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base, "findings": [],
        })
        dup_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=200 attempt=1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=100 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {state_json} -->\n"
                "Security review: no findings.\n"
            ),
        }
        r100 = make_run(100, started_at="2026-12-31T09:00:00Z")
        r200 = make_run(200, started_at="2026-12-31T09:05:00Z")
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(FakeForge({100: r100, 200: r200}, [r100, r200]), [dup_comment], head, 42, "main", base)
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 2a. Undated pending rerun with higher run ID falls back to (run_id, attempt) and beats older dated clean run.
        r300_dated = make_run(300, started_at="2026-12-31T10:00:00Z")
        r301_undated = make_run(301, status="in_progress", conclusion=None)
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge({300: r300_dated, 301: r301_undated}, [r300_dated, r301_undated]),
                [make_comment(300)], head, 42, "main", base,
            )

        # 2b. Sub-microsecond ISO UTC timestamp parses cleanly and supersedes an earlier timestamp.
        r299_submicro = make_run(
            299, attempt=2, status="in_progress", conclusion=None,
            started_at="2026-12-31T10:00:00.5000001Z",
        )
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge({300: r300_dated, 299: r299_submicro}, [r300_dated, r299_submicro]),
                [make_comment(300)], head, 42, "main", base,
            )

        # 3. Malformed jobs payload (null steps, non-dict job/step) fails closed with ValueError.
        malformed_jobs = {
            "jobs": [
                "bad-job",
                {"status": "completed", "conclusion": "success", "steps": None},
                {"status": "completed", "conclusion": "success", "steps": ["bad-step"]},
            ]
        }
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                FakeForge({300: r300_dated}, [r300_dated], jobs_payload=malformed_jobs),
                [make_comment(300)], head, 42, "main", base,
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 4. Deadline expiring during read / read_paginated / capabilities reports exhausted wait budget
        # for both nonzero exit and subprocess.TimeoutExpired; unbounded timeout reports retryable error.
        class ExpiringForge(Forge):
            def __init__(self, *, raise_timeout=False):
                self._raise_timeout = raise_timeout
                super().__init__("LesserLasagna/Crust", execute=self._exec)

            def _exec(self, argv, timeout=None):
                time.sleep(0.05)
                if self._raise_timeout:
                    raise subprocess.TimeoutExpired(argv, timeout)
                return (1, "")

        for raise_timeout in (False, True):
            exp = ExpiringForge(raise_timeout=raise_timeout)
            for label, call in (
                ("read", lambda f=exp: f.read("api", "repos/LesserLasagna/Crust")),
                ("read_paginated", lambda f=exp: f.read_paginated("repos/LesserLasagna/Crust/issues")),
                ("capabilities", exp.capabilities),
            ):
                with self.subTest(raise_timeout=raise_timeout, call=label):
                    with exp.bounded(time.monotonic() + 0.01):
                        with self.assertRaisesRegex(ValueError, "external wait budget exhausted"):
                            call()

        unbounded_exp = ExpiringForge(raise_timeout=True)
        with self.assertRaisesRegex(ValueError, "forge read timed out; retry"):
            unbounded_exp.read("api", "repos/LesserLasagna/Crust")

        # 5. Mixed-timestamp 3-session cycle (dated clean 300 @ 10:00, newer 100 @ 11:00, undated 200)
        # must stay order-independent and fail closed in both enumeration orders.
        r300_cycle = make_run(300, started_at="2026-12-31T10:00:00Z")
        for label, status_100, concl_100, status_200, concl_200, expect_pending in (
            ("pending", "in_progress", None, "queued", None, True),
            ("failed", "completed", "failure", "completed", "failure", False),
        ):
            r100_late = make_run(100, status=status_100, conclusion=concl_100, started_at="2026-12-31T11:00:00Z")
            r200_undated = make_run(200, status=status_200, conclusion=concl_200)
            for order in ([r100_late, r200_undated, r300_cycle], [r200_undated, r100_late, r300_cycle]):
                with self.subTest(case=label, first=order[0]["id"]):
                    if expect_pending:
                        with self.assertRaises(ReviewEvidencePending):
                            completed_review_details(
                                FakeForge({100: r100_late, 200: r200_undated, 300: r300_cycle}, order),
                                [make_comment(300)], head, 42, "main", base,
                            )
                    else:
                        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                            completed_review_details(
                                FakeForge({100: r100_late, 200: r200_undated, 300: r300_cycle}, order),
                                [make_comment(300)], head, 42, "main", base,
                            )
                        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 6. Ambiguous duplicate completion markers against a trusted ancestor base block older clean evidence.
        old_base = "c" * 40
        ancestor_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": old_base, "findings": [],
        })
        r400 = dict(make_run(400, started_at="2026-12-31T09:00:00Z"),
                    pull_requests=[{"number": 42, "base": {"ref": "main", "sha": old_base}}])
        r401 = dict(make_run(401, started_at="2026-12-31T09:05:00Z"),
                    pull_requests=[{"number": 42, "base": {"ref": "main", "sha": old_base}}])
        r402 = dict(make_run(402, started_at="2026-12-31T09:06:00Z"),
                    pull_requests=[{"number": 42, "base": {"ref": "main", "sha": old_base}}])
        clean_ancestor = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=400 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {ancestor_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        dup_ancestor = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=401 attempt=1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=402 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {ancestor_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                FakeForge({400: r400, 401: r401, 402: r402}, []),
                [clean_ancestor, dup_ancestor], head, 42, "main", base,
                is_trusted_ancestor=lambda a, b: (a, b) == (old_base, base),
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 7. Obsolete sticky skip must not fetch prior-attempt jobs when newer clean run 2 wins.
        class SkipJobsErrorForge(FakeForge):
            def api(self, endpoint):
                if endpoint == "actions/runs/1/attempts/1/jobs?per_page=100":
                    raise ValueError("unavailable")
                return super().api(endpoint)

        r1_skip = make_run(1, attempt=2, started_at="2026-12-31T08:00:00Z")
        r2_clean = make_run(2, attempt=1, started_at="2026-12-31T08:10:00Z")
        sticky_r1 = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-state:v1 {json.dumps({'head': head, 'securityReviewedHead': head, 'securityReviewedBase': base, 'findings': []})} -->\n"
                "## Review skipped\n"
                f"<!-- droid-review-completed:v1 head={head} run=1 attempt=2 -->\n"
            ),
        }
        run_id, _, _ = completed_review_details(
            SkipJobsErrorForge({1: r1_skip, 2: r2_clean}, [r1_skip, r2_clean]),
            [sticky_r1, make_comment(2)], head, 42, "main", base,
        )
        self.assertEqual(run_id, 2)

        # 8. Cross-run sticky skip finds earlier succeeded attempt 1 when attempt 2 skipped Droid.
        class AttemptJobsForge(FakeForge):
            def api(self, endpoint):
                if endpoint == "actions/runs/10/attempts/2/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "skipped"},
                    ]}]}
                return super().api(endpoint)

        r10_a2 = make_run(10, attempt=2, started_at="2026-12-31T08:00:00Z")
        r11_sk = make_run(11, attempt=1, started_at="2026-12-31T08:10:00Z")
        sticky_r11 = dict(sticky_r1, body=sticky_r1["body"].replace("run=1 attempt=2", "run=11 attempt=1"))
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                AttemptJobsForge({10: r10_a2, 11: r11_sk}, [r10_a2, r11_sk]),
                [sticky_r11], head, 42, "main", base,
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 9. Newer unlisted failed run on accepted ancestor base vetoes older clean stale-base review.
        r403_fail = dict(make_run(403, status="completed", conclusion="failure", started_at="2026-12-31T09:10:00Z"),
                         pull_requests=[{"number": 42, "base": {"ref": "main", "sha": old_base}}])
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                FakeForge({400: r400}, [r403_fail]),
                [clean_ancestor], head, 42, "main", base,
                is_trusted_ancestor=lambda a, b: (a, b) == (old_base, base),
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 10. Lower-ID undated runs fail closed conservatively against dated clean run 300.
        r200_q = make_run(200, status="queued", conclusion=None)
        r200_f = make_run(200, status="completed", conclusion="failure")
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(FakeForge({300: r300_dated}, [r200_q]), [make_comment(300)], head, 42, "main", base)
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(FakeForge({300: r300_dated}, [r200_f]), [make_comment(300)], head, 42, "main", base)
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 11. Duplicate ancestor markers classify live queued rerun attempt 2 as Pending and ignore future attempts.
        r401_q2 = dict(make_run(401, attempt=2, status="queued", conclusion=None),
                       pull_requests=[{"number": 42, "base": {"ref": "main", "sha": old_base}}])
        dup_live = dict(dup_ancestor, body=dup_ancestor["body"].replace("run=402 attempt=1", "run=400 attempt=1"))
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge({400: r400, 401: r401_q2}, []),
                [clean_ancestor, dup_live], head, 42, "main", base,
                is_trusted_ancestor=lambda a, b: (a, b) == (old_base, base),
            )
        dup_future = dict(dup_ancestor, body=dup_ancestor["body"].replace(
            "run=401 attempt=1", "run=401 attempt=5",
        ).replace("run=402 attempt=1", "run=402 attempt=5"))
        run_id, _, _ = completed_review_details(
            FakeForge({400: r400, 401: r401_q2, 402: r402}, []),
            [clean_ancestor, dup_future], head, 42, "main", base,
            is_trusted_ancestor=lambda a, b: (a, b) == (old_base, base),
        )
        self.assertEqual(run_id, 400)

        # 12. Discovery seeing attempt 2 with skipped Droid steps invalidates attempt-1 receipt.
        r500_a1 = make_run(500, attempt=1, started_at="2026-12-31T10:00:00Z")
        r500_a2 = make_run(500, attempt=2, started_at="2026-12-31T10:05:00Z")
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                _StubForge({500: r500_a1}, [r500_a2], jobs_by_key={(500, 2): _make_jobs("skipped")}),
                [make_comment(500, attempt=1)], head, 42, "main", base,
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 13. Newer commentless failure on a second distinct trusted ancestor vetoes older clean receipt.
        other_old = "d" * 40
        r501_fail = _make_run(501, status="completed", conclusion="failure",
                              started_at="2026-12-31T09:10:00Z", base=other_old)
        with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
            completed_review_details(
                FakeForge({400: r400}, [r501_fail]), [clean_ancestor], head, 42, "main", base,
                is_trusted_ancestor=lambda a, b: b == base and a in (old_base, other_old),
            )
        self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 14. Newer ancestor-base skip vetoes older clean ancestor receipt for both Droid conclusions.
        r502_skip = _make_run(502, started_at="2026-12-31T09:10:00Z", base=old_base)
        for droid_conclusion in ("skipped", "success"):
            with self.subTest(droid_conclusion=droid_conclusion):
                with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                    completed_review_details(
                        _StubForge({400: r400, 502: r502_skip}, [r502_skip],
                                   jobs_by_key={(502, 1): _make_jobs(droid_conclusion)}),
                        [clean_ancestor, make_comment(502, reviewed_base=old_base, skipped=True)],
                        head, 42, "main", base,
                        is_trusted_ancestor=lambda a, b: (a, b) == (old_base, base),
                    )
                self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 15. Skipped completion published while its workflow run is still in progress stays Pending.
        r505_live = make_run(505, status="in_progress", conclusion=None)
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge({505: r505_live}, [r505_live]),
                [make_comment(505, skipped=True)], head, 42, "main", base,
            )

        # 16. Superseded run 11 (attempt 2 skipped) blocks fallback to older clean run 10 (even open/unresolved).
        r10_ok = make_run(10, attempt=1, started_at="2026-12-31T10:00:00Z")
        r11_a1 = make_run(11, attempt=1, started_at="2026-12-31T10:05:00Z")
        r11_a2 = make_run(11, attempt=2, started_at="2026-12-31T10:10:00Z")
        for detail_r11 in (r11_a1, r11_a2):
            for r11_findings, req_res in (([], True), ([{"id": "f-1", "state": "open", "sev": "P1"}], False)):
                with self.subTest(detail_attempt=detail_r11["run_attempt"], require_resolved=req_res):
                    with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                        completed_review_details(
                            _StubForge({10: r10_ok, 11: detail_r11}, [r10_ok, r11_a2],
                                       jobs_by_key={(11, 2): _make_jobs("skipped")}),
                            [make_comment(10), make_comment(11, findings=r11_findings)],
                            head, 42, "main", base, require_resolved=req_res,
                        )
                    self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 17. Incomplete ancestor receipt (missing state marker) fails closed instead of looping Pending.
        r510 = _make_run(510, started_at="2026-12-31T09:10:00Z", base=old_base)
        missing_state_510 = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=510 attempt=1 -->\n"
                "Security review: no findings.\n"
            ),
        }
        for prior_comments in ([missing_state_510], [clean_ancestor, missing_state_510]):
            with self.subTest(prior_count=len(prior_comments)):
                with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                    completed_review_details(
                        FakeForge({400: r400, 510: r510}, [r510]),
                        prior_comments, head, 42, "main", base,
                        is_trusted_ancestor=lambda a, b: (a, b) == (old_base, base),
                    )
                self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))


def load_tests(_loader, _tests, _pattern):
    return unittest.TestSuite(
        FactoryForgeTests(name)
        for name in (
            "rejects_blockquote_skip_banner_with_previous_review_history",
            "parses_top_level_active_markers_and_enforces_session_precedence",
            "enforces_newer_invalid_review_precedence_reruns_and_explicit_ancestry_verifier",
            "authenticates_incomplete_completions_and_preserves_session_precedence",
            "verifies_unpublished_runs_mismatched_base_receipts_and_mid_check_reruns",
            "treats_unobserved_newer_successful_run_as_pending_and_keeps_older_ignored",
            "extracts_flat_and_nested_open_review_findings",
            "rejects_non_callable_ancestry_verifier_and_bounds_forge_deadline",
            "fails_closed_on_same_session_active_tie_and_rejects_duplicate_state_markers",
            "resolves_finding_states_with_dismissed_precedence",
            "verifies_stale_base_ancestry_gating_skipped_rerun_and_conflicting_session_payloads",
            "orders_reruns_chronologically_checks_droid_steps_and_authenticates_skips",
            "fails_closed_on_duplicate_completed_markers_undated_runs_malformed_jobs_and_deadline_expiry",
        )
    )


if __name__ == "__main__":
    unittest.main()
