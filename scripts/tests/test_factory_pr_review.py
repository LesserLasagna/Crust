"""Offline tests for scripts/pr-lean-review, scripts/check-pr-comments, and delivery lean-review guard."""

from __future__ import annotations

import importlib.machinery
import importlib.util
import io
import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
LEAN_SCRIPT = REPO_ROOT / "scripts" / "pr-lean-review"
CHECK_SCRIPT = REPO_ROOT / "scripts" / "check-pr-comments"
sys.path.insert(0, str(REPO_ROOT / "scripts"))
from factorylib.delivery import unaddressed_lean_review  # noqa: E402


def load_script(name: str, path: Path):
    loader = importlib.machinery.SourceFileLoader(name, str(path))
    spec = importlib.util.spec_from_loader(name, loader)
    assert spec is not None
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


HEAD_A = "a" * 40
HEAD_B = "b" * 40


class PrLeanReviewTests(unittest.TestCase):
    def setUp(self):
        self.mod = load_script("pr_lean_review", LEAN_SCRIPT)

    def test_skips_when_claude_unavailable_and_fails_with_require_flag(self):
        with mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": "/nonexistent/claude-bin"}, clear=False):
            err = io.StringIO()
            with mock.patch("sys.stderr", err):
                rc = self.mod.main(["42"])
            self.assertEqual(rc, 0)
            self.assertIn("skipped", err.getvalue())

            err2 = io.StringIO()
            with mock.patch("sys.stderr", err2):
                rc2 = self.mod.main(["42", "--require-claude"])
            self.assertEqual(rc2, 2)

    def test_refuses_invalid_pr_and_non_open_pr(self):
        with mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": sys.executable}, clear=False):
            self.assertEqual(self.mod.main(["abc"]), 2)
            with mock.patch.object(
                self.mod,
                "fetch_pr_meta",
                return_value={"number": 42, "state": "MERGED", "headRefOid": HEAD_A, "baseRefName": "main"},
            ):
                self.assertEqual(self.mod.main(["42"]), 2)

    def test_idempotency_and_force_and_sanitized_env(self):
        pr_meta = {
            "number": 42,
            "title": "feat(factory): test",
            "state": "OPEN",
            "isDraft": False,
            "headRefOid": HEAD_A,
            "baseRefName": "main",
        }
        already = [{"body": f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->\nok"}]

        with (
            mock.patch.dict(
                os.environ,
                {
                    "FACTORY_CLAUDE_BIN": sys.executable,
                    "GH_TOKEN": "gh-secret",
                    "GITHUB_TOKEN": "github-secret",
                    "PIPELINE_GH_TOKEN": "pipe-secret",
                    "FACTORY_API_KEY": "factory-secret",
                },
                clear=False,
            ),
            mock.patch.object(self.mod, "fetch_pr_meta", return_value=pr_meta),
            mock.patch.object(self.mod, "fetch_issue_comments", return_value=already),
            mock.patch.object(self.mod, "run_claude") as run_mock,
        ):
            out = io.StringIO()
            with mock.patch("sys.stdout", out):
                self.assertEqual(self.mod.main(["42"]), 0)
            self.assertIn("already reviewed", out.getvalue())
            run_mock.assert_not_called()

        clean_env = self.mod.sanitized_claude_env(
            {
                "PATH": "/usr/bin",
                "GH_TOKEN": "x",
                "GITHUB_TOKEN": "y",
                "PIPELINE_GH_TOKEN": "z",
                "FACTORY_API_KEY": "w",
                "ANTHROPIC_API_KEY": "keep",
            }
        )
        self.assertEqual(clean_env, {"PATH": "/usr/bin", "ANTHROPIC_API_KEY": "keep"})

    def test_verdict_classification_and_dry_run_and_posting(self):
        self.assertEqual(self.mod.classify_verdict("### Summary\nNo issues.\nVerdict: CLEAN"), "clean")
        self.assertEqual(self.mod.classify_verdict("### Findings\nfoo.rs:1\nVerdict: FINDINGS"), "findings")
        self.assertEqual(self.mod.classify_verdict("No explicit verdict line here"), "findings")

        pr_meta = {
            "number": 42,
            "title": "feat(factory): test",
            "state": "OPEN",
            "isDraft": False,
            "headRefOid": HEAD_A,
            "baseRefName": "main",
        }
        with (
            mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": sys.executable}, clear=False),
            mock.patch.object(self.mod, "fetch_pr_meta", return_value=pr_meta),
            mock.patch.object(self.mod, "fetch_issue_comments", return_value=[]),
            mock.patch.object(
                self.mod,
                "run_claude",
                return_value="### Recommendation\nNo recommendation.\n\nVerdict: CLEAN",
            ) as run_mock,
            mock.patch.object(self.mod, "post_comment") as post_mock,
        ):
            out = io.StringIO()
            with mock.patch("sys.stdout", out):
                self.assertEqual(self.mod.main(["42", "--dry-run"]), 0)
            self.assertIn(f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->", out.getvalue())
            self.assertNotIn("Co-Authored-By", out.getvalue())
            run_mock.assert_called_once()
            self.assertEqual(run_mock.call_args.kwargs["model"], "opus")
            post_mock.assert_not_called()

            self.assertEqual(self.mod.main(["42"]), 0)
            post_mock.assert_called_once()
            posted_body = post_mock.call_args.args[3]
            self.assertIn(f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->", posted_body)

    def test_run_claude_invokes_opus_plan_mode_with_stripped_env(self):
        fake_proc = subprocess.CompletedProcess(args=[], returncode=0, stdout="Verdict: CLEAN\n", stderr="")
        with (
            mock.patch.dict(
                os.environ,
                {"GH_TOKEN": "secret", "GITHUB_TOKEN": "secret", "PIPELINE_GH_TOKEN": "secret", "FACTORY_API_KEY": "secret"},
                clear=False,
            ),
            mock.patch("subprocess.run", return_value=fake_proc) as run_mock,
        ):
            result = self.mod.run_claude("/usr/bin/claude", model="opus", prompt="review", timeout=60)
        self.assertEqual(result, "Verdict: CLEAN")
        cmd = run_mock.call_args.args[0]
        self.assertEqual(cmd, ["/usr/bin/claude", "--model", "opus", "--permission-mode", "plan", "-p", "review"])
        env = run_mock.call_args.kwargs["env"]
        for key in ("GH_TOKEN", "GITHUB_TOKEN", "PIPELINE_GH_TOKEN", "FACTORY_API_KEY"):
            self.assertNotIn(key, env)

    def test_truncated_comments_fail_closed(self):
        fake = subprocess.CompletedProcess(args=[], returncode=0, stdout=json.dumps([{"body": "x"}] * 100), stderr="")
        with mock.patch("subprocess.run", return_value=fake):
            with self.assertRaises(ValueError):
                self.mod.fetch_issue_comments("gh", "LesserLasagna/Crust", 42)


class CheckPrCommentsTests(unittest.TestCase):
    def setUp(self):
        self.mod = load_script("check_pr_comments", CHECK_SCRIPT)

    def test_clean_pr_and_superseded_head_findings_pass(self):
        threads = [{"id": "t1", "isResolved": True, "isOutdated": False, "path": "a.rs", "line": 1, "comments": {"nodes": []}}]
        comments = [
            {"body": f"<!-- crust-lean-review:v1 head={HEAD_B} status=findings -->\nold", "html_url": "https://x/1"},
            {"body": f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->\nok", "html_url": "https://x/2"},
        ]
        res = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            review_decision="APPROVED",
            threads=threads,
            issue_comments=comments,
            require_lean_review=True,
        )
        self.assertTrue(res["ok"])
        self.assertEqual(res["lean_review_status"], "clean")

    def test_unresolved_thread_changes_requested_and_missing_lean_review_fail(self):
        threads = [
            {
                "id": "t1",
                "isResolved": False,
                "isOutdated": False,
                "path": "crates/crust-app/src/app.rs",
                "line": 12,
                "comments": {"nodes": [{"author": {"login": "bot"}, "url": "https://x/t1", "body": "Fix me"}]},
            }
        ]
        res = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            review_decision="CHANGES_REQUESTED",
            threads=threads,
            issue_comments=[],
            require_lean_review=True,
        )
        self.assertFalse(res["ok"])
        self.assertEqual(len(res["unresolved_threads"]), 1)
        self.assertEqual(res["unaddressed_comments"][0]["kind"], "missing_lean_review")
        report = self.mod.format_report(res)
        self.assertIn("CHANGES_REQUESTED", report)
        self.assertIn("crates/crust-app/src/app.rs:12", report)

    def test_lean_review_and_fallback_findings_require_later_addressed_marker(self):
        comments = [
            {"body": f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->\nissue", "html_url": "https://x/1"},
            {
                "body": f"## Claude Automated Review (Fallback)\n\n- **Head commit**: `{HEAD_A}`\n\n### Blocking Findings\n- file.rs:10 bug",
                "html_url": "https://x/2",
            },
        ]
        res = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            review_decision=None,
            threads=[],
            issue_comments=comments,
        )
        self.assertFalse(res["ok"])
        kinds = {item["kind"] for item in res["unaddressed_comments"]}
        self.assertEqual(kinds, {"lean_review_findings", "claude_fallback_blocking"})

        addressed = [*comments, {"body": f"<!-- crust-review-addressed:v1 head={HEAD_A} -->\nanswered", "html_url": "https://x/3"}]
        res2 = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            review_decision=None,
            threads=[],
            issue_comments=addressed,
        )
        self.assertTrue(res2["ok"])

        none_fallback = [
            {
                "body": f"## Claude Automated Review (Fallback)\n\n- **Head commit**: `{HEAD_A}`\n\n### Blocking Findings\nNone.",
                "html_url": "https://x/4",
            }
        ]
        res3 = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            review_decision=None,
            threads=[],
            issue_comments=none_fallback,
        )
        self.assertTrue(res3["ok"])

    def test_cli_fails_closed_on_head_mismatch_and_pagination_overflow(self):
        pr_data = {"state": "OPEN", "headRefOid": HEAD_A, "reviewDecision": None, "reviewThreads": {"nodes": []}}
        with (
            mock.patch.object(self.mod, "fetch_pr_threads", return_value=pr_data),
            mock.patch.object(self.mod, "fetch_issue_comments", return_value=[]),
        ):
            self.assertEqual(self.mod.main(["42", "--head-sha", HEAD_B]), 2)
            out = io.StringIO()
            with mock.patch("sys.stdout", out):
                self.assertEqual(self.mod.main(["42", "--json"]), 0)
            self.assertTrue(json.loads(out.getvalue())["ok"])

        overflow = json.dumps(
            {
                "data": {
                    "repository": {
                        "pullRequest": {
                            "state": "OPEN",
                            "headRefOid": HEAD_A,
                            "reviewThreads": {"pageInfo": {"hasNextPage": True}, "nodes": []},
                        }
                    }
                }
            }
        )
        with mock.patch("subprocess.run", return_value=subprocess.CompletedProcess([], 0, overflow, "")):
            with self.assertRaises(ValueError):
                self.mod.fetch_pr_threads("gh", "LesserLasagna", "Crust", 42)


class DeliveryLeanReviewGuardTests(unittest.TestCase):
    def test_unaddressed_lean_review_blocks_only_current_head_findings(self):
        self.assertFalse(unaddressed_lean_review([], HEAD_A))
        self.assertFalse(
            unaddressed_lean_review(
                [{"body": f"<!-- crust-lean-review:v1 head={HEAD_B} status=findings -->"}],
                HEAD_A,
            )
        )
        self.assertTrue(
            unaddressed_lean_review(
                [{"body": f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->"}],
                HEAD_A,
            )
        )
        self.assertFalse(
            unaddressed_lean_review(
                [
                    {"body": f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->"},
                    {"body": f"<!-- crust-review-addressed:v1 head={HEAD_A} -->"},
                ],
                HEAD_A,
            )
        )
        self.assertFalse(
            unaddressed_lean_review(
                [
                    {"body": f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->"},
                    {"body": f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->"},
                ],
                HEAD_A,
            )
        )
        self.assertTrue(
            unaddressed_lean_review(
                [
                    {"body": f"<!-- crust-review-addressed:v1 head={HEAD_A} -->"},
                    {"body": f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->"},
                ],
                HEAD_A,
            )
        )


if __name__ == "__main__":
    unittest.main()
