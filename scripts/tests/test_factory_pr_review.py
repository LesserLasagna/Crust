"""Offline tests for scripts/pr-lean-review, scripts/check-pr-comments, and shared PR-review helpers."""

from __future__ import annotations

import importlib.machinery
import importlib.util
import io
import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
LEAN_SCRIPT = REPO_ROOT / "scripts" / "pr-lean-review"
CHECK_SCRIPT = REPO_ROOT / "scripts" / "check-pr-comments"
sys.path.insert(0, str(REPO_ROOT / "scripts"))
from factorylib.delivery import unaddressed_lean_review  # noqa: E402
from factorylib.forge import Forge  # noqa: E402
from factorylib.quality import SECRETS  # noqa: E402


def load_script(name: str, path: Path):
    loader = importlib.machinery.SourceFileLoader(name, str(path))
    spec = importlib.util.spec_from_loader(name, loader)
    assert spec is not None
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


def trusted_comment(body: str, *, assoc: str = "OWNER", url: str = "https://x/c", login: str = "LesserLasagna"):
    return {"body": body, "author_association": assoc, "user": {"login": login}, "html_url": url}


HEAD_A = "a" * 40
HEAD_B = "b" * 40
PR_META = {
    "title": "feat(factory): test",
    "state": "OPEN",
    "headRefOid": HEAD_A,
    "baseRefName": "main",
}
SAMPLE_DIFF = "diff --git a/foo.rs b/foo.rs\n+fn ok() {}\n"


class PrLeanReviewTests(unittest.TestCase):
    def setUp(self):
        self.mod = load_script("pr_lean_review", LEAN_SCRIPT)

    def test_skips_when_claude_unavailable_and_fails_with_require_flag(self):
        with mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": "/nonexistent/claude-bin"}, clear=False):
            err = io.StringIO()
            with mock.patch("sys.stderr", err):
                self.assertEqual(self.mod.main(["42"]), 0)
            self.assertIn("skipped", err.getvalue())
            err2 = io.StringIO()
            with mock.patch("sys.stderr", err2):
                self.assertEqual(self.mod.main(["42", "--require-claude"]), 2)

    def test_refuses_invalid_pr_and_non_open_pr(self):
        with mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": sys.executable}, clear=False):
            self.assertEqual(self.mod.main(["abc"]), 2)
            with mock.patch.object(
                self.mod,
                "fetch_pr_meta",
                return_value={"state": "MERGED", "headRefOid": HEAD_A, "baseRefName": "main", "title": "t"},
            ):
                self.assertEqual(self.mod.main(["42"]), 2)

    def test_fetch_pr_meta_requests_only_used_fields(self):
        fake = subprocess.CompletedProcess([], 0, json.dumps(PR_META), "")
        with mock.patch("subprocess.run", return_value=fake) as run_mock:
            self.mod.fetch_pr_meta("gh", "LesserLasagna/Crust", 42)
        cmd = run_mock.call_args.args[0]
        json_idx = cmd.index("--json") + 1
        self.assertEqual(cmd[json_idx], "title,state,headRefOid,baseRefName")

    def test_diff_fetch_rejects_empty_or_oversized_without_posting(self):
        with mock.patch("subprocess.run", return_value=subprocess.CompletedProcess([], 0, "  \n", "")):
            with self.assertRaises(ValueError):
                self.mod.fetch_pr_diff("gh", "LesserLasagna/Crust", 42)
        huge = "x" * (self.mod.MAX_DIFF_CHARS + 1)
        with mock.patch("subprocess.run", return_value=subprocess.CompletedProcess([], 0, huge, "")):
            with self.assertRaises(ValueError):
                self.mod.fetch_pr_diff("gh", "LesserLasagna/Crust", 42)

        with (
            mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": sys.executable}, clear=False),
            mock.patch.object(self.mod, "fetch_pr_meta", return_value=PR_META),
            mock.patch.object(Forge, "fetch_issue_comments", return_value=[]),
            mock.patch.object(self.mod, "fetch_pr_diff", side_effect=ValueError("diff unavailable")),
            mock.patch.object(self.mod, "run_claude") as run_mock,
            mock.patch.object(self.mod, "post_comment") as post_mock,
        ):
            self.assertEqual(self.mod.main(["42"]), 2)
            run_mock.assert_not_called()
            post_mock.assert_not_called()

    def test_idempotency_ignores_untrusted_and_quoted_markers(self):
        untrusted_and_quoted = [
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->", assoc="NONE"),
            trusted_comment(f"quoted:\n<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->", assoc="OWNER"),
        ]
        self.assertFalse(self.mod.has_review_for_head(untrusted_and_quoted, HEAD_A))

        already = [trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->\nok", assoc="OWNER")]
        with (
            mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": sys.executable}, clear=False),
            mock.patch.object(self.mod, "fetch_pr_meta", return_value=PR_META),
            mock.patch.object(Forge, "fetch_issue_comments", return_value=already),
            mock.patch.object(self.mod, "run_claude") as run_mock,
        ):
            out = io.StringIO()
            with mock.patch("sys.stdout", out):
                self.assertEqual(self.mod.main(["42"]), 0)
            self.assertIn("already reviewed", out.getvalue())
            run_mock.assert_not_called()

    def test_verdict_classification_requires_sole_final_line(self):
        self.assertEqual(self.mod.classify_verdict("### Summary\nNo issues.\nVerdict: CLEAN"), "clean")
        self.assertEqual(self.mod.classify_verdict("### Findings\nfoo.rs:1\nVerdict: FINDINGS"), "findings")
        self.assertEqual(self.mod.classify_verdict("Verdict: CLEAN\n\nBlocking finding below!"), "findings")
        self.assertEqual(self.mod.classify_verdict("Verdict: FINDINGS\nVerdict: CLEAN"), "findings")
        self.assertEqual(self.mod.classify_verdict("No explicit verdict line"), "findings")
        self.assertEqual(self.mod.classify_verdict(""), "findings")

    def test_run_claude_is_isolated_and_strips_shared_secrets(self):
        observed: dict[str, object] = {}

        def fake_run(cmd, **kwargs):
            observed["cmd"] = cmd
            observed["cwd"] = kwargs["cwd"]
            observed["cwd_entries"] = os.listdir(kwargs["cwd"])
            observed["env"] = kwargs["env"]
            return subprocess.CompletedProcess(cmd, 0, "Verdict: CLEAN\n", "")

        secret_env = {key: "secret" for key in SECRETS}
        secret_env["ANTHROPIC_API_KEY"] = "keep"
        with (
            mock.patch.dict(os.environ, secret_env, clear=False),
            mock.patch("subprocess.run", side_effect=fake_run),
        ):
            result = self.mod.run_claude("/usr/bin/claude", model="opus", prompt="review", timeout=60)

        self.assertEqual(result, "Verdict: CLEAN")
        self.assertEqual(
            observed["cmd"],
            [
                "/usr/bin/claude",
                "--model",
                "opus",
                "--permission-mode",
                "plan",
                "--strict-mcp-config",
                "--mcp-config",
                '{"mcpServers":{}}',
                "--setting-sources",
                "user",
                "-p",
                "review",
            ],
        )
        self.assertEqual(observed["cwd_entries"], [])
        self.assertNotEqual(Path(str(observed["cwd"])).resolve(), REPO_ROOT.resolve())
        env = observed["env"]
        assert isinstance(env, dict)
        for key in SECRETS:
            self.assertNotIn(key, env)
        self.assertEqual(env["ANTHROPIC_API_KEY"], "keep")

    def test_dry_run_and_posting_include_diff_and_no_ai_attribution(self):
        with (
            mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": sys.executable}, clear=False),
            mock.patch.object(self.mod, "fetch_pr_meta", return_value=PR_META),
            mock.patch.object(Forge, "fetch_issue_comments", return_value=[]),
            mock.patch.object(self.mod, "fetch_pr_diff", return_value=SAMPLE_DIFF),
            mock.patch.object(
                self.mod,
                "run_claude",
                return_value="### Recommendation\nNo recommendation.\n\nVerdict: CLEAN",
            ) as run_mock,
            mock.patch.object(self.mod, "post_comment") as post_mock,
        ):
            out = io.StringIO()
            with mock.patch("sys.stdout", out):
                self.assertEqual(self.mod.main(["#42", "--dry-run"]), 0)
            self.assertIn(f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->", out.getvalue())
            self.assertIn("fn ok() {}", run_mock.call_args.kwargs["prompt"])
            self.assertNotIn("Co-Authored-By", out.getvalue())
            post_mock.assert_not_called()

            self.assertEqual(self.mod.main(["42"]), 0)
            post_mock.assert_called_once()

    def test_concurrent_non_force_runs_publish_at_most_once(self):
        stored_comments: list[dict[str, object]] = []
        store_lock = threading.Lock()
        first_entered = threading.Event()

        def fake_fetch(_self, _pr):
            with store_lock:
                return list(stored_comments)

        def fake_post(_gh, _repo, _pr, body):
            with store_lock:
                stored_comments.append(trusted_comment(body, assoc="OWNER"))

        def fake_claude(_bin, *, model, prompt, timeout):
            if not first_entered.is_set():
                first_entered.set()
                return "Verdict: FINDINGS"
            return "Verdict: CLEAN"

        results: list[int] = []
        with (
            mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": sys.executable}, clear=False),
            mock.patch.object(self.mod, "fetch_pr_meta", return_value=PR_META),
            mock.patch.object(Forge, "fetch_issue_comments", side_effect=fake_fetch, autospec=True),
            mock.patch.object(self.mod, "fetch_pr_diff", return_value=SAMPLE_DIFF),
            mock.patch.object(self.mod, "run_claude", side_effect=fake_claude),
            mock.patch.object(self.mod, "post_comment", side_effect=fake_post),
        ):
            t1 = threading.Thread(target=lambda: results.append(self.mod.main(["42"])))
            t2 = threading.Thread(target=lambda: results.append(self.mod.main(["42"])))
            t1.start()
            t2.start()
            t1.join(timeout=10)
            t2.join(timeout=10)

        self.assertEqual(results, [0, 0])
        self.assertEqual(len(stored_comments), 1)

    def test_justfile_preserves_hash_prefixed_pr_numbers(self):
        justfile = (REPO_ROOT / "justfile").read_text(encoding="utf-8")
        self.assertIn('[positional-arguments]\nlean-review pr *args:\n    scripts/pr-lean-review "$@"', justfile)
        self.assertIn('[positional-arguments]\ncheck-pr-comments pr *args:\n    scripts/check-pr-comments "$@"', justfile)


class CheckPrCommentsTests(unittest.TestCase):
    def setUp(self):
        self.mod = load_script("check_pr_comments", CHECK_SCRIPT)

    def test_query_requests_only_first_thread_comment(self):
        self.assertIn("comments(first: 1)", self.mod.PR_THREADS_QUERY)
        self.assertNotIn("comments(first: 10)", self.mod.PR_THREADS_QUERY)

    def test_clean_pr_and_superseded_head_findings_pass(self):
        threads = [{"id": "t1", "isResolved": True, "isOutdated": False, "path": "a.rs", "line": 1, "comments": {"nodes": []}}]
        comments = [
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_B} status=findings -->\nold", url="https://x/1"),
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->\nok", url="https://x/2"),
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

    def test_untrusted_and_quoted_markers_cannot_clear_findings(self):
        comments = [
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->\nbug", url="https://x/1"),
            trusted_comment(f"<!-- crust-review-addressed:v1 head={HEAD_A} -->\nspoof", assoc="NONE", url="https://x/2"),
            trusted_comment(f"quote:\n<!-- crust-review-addressed:v1 head={HEAD_A} -->", assoc="OWNER", url="https://x/3"),
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->\nspoof", assoc="CONTRIBUTOR", url="https://x/4"),
        ]
        res = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            review_decision=None,
            threads=[],
            issue_comments=comments,
        )
        self.assertFalse(res["ok"])
        self.assertEqual([i["kind"] for i in res["unaddressed_comments"]], ["lean_review_findings"])

    def test_fallback_head_binding_and_empty_blocking_section(self):
        stale_metadata_matching_prose = [
            trusted_comment(
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_B}`\n\n"
                f"### Blocking Findings\n- regression relative to `{HEAD_A}`\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/stale",
            )
        ]
        res_stale = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            review_decision=None,
            threads=[],
            issue_comments=stale_metadata_matching_prose,
        )
        self.assertTrue(res_stale["ok"])

        empty_adjacent = [
            trusted_comment(
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n\n"
                f"### Blocking Findings\n### Summary\nLooks good.\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/empty",
            )
        ]
        res_empty = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            review_decision=None,
            threads=[],
            issue_comments=empty_adjacent,
        )
        self.assertTrue(res_empty["ok"])

        real_finding_then_heading = [
            trusted_comment(
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n\n"
                f"### Blocking Findings\n- foo.rs:10 panic\n### Summary\nNeeds fix.\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/real",
            )
        ]
        res_real = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            review_decision=None,
            threads=[],
            issue_comments=real_finding_then_heading,
        )
        self.assertFalse(res_real["ok"])
        self.assertEqual([i["kind"] for i in res_real["unaddressed_comments"]], ["claude_fallback_blocking"])

    def test_thread_validation_uses_shared_fail_closed_contract(self):
        bad_payloads = [
            {"reviewThreads": {"nodes": []}},  # missing pageInfo
            {"reviewThreads": {"pageInfo": {"hasNextPage": False}}},  # missing nodes
            {"reviewThreads": {"pageInfo": {"hasNextPage": False}, "nodes": ["bad"]}},  # malformed node
            {"reviewThreads": {"pageInfo": {"hasNextPage": True}, "nodes": []}},  # overflow
        ]
        for pr_obj in bad_payloads:
            payload = json.dumps({"data": {"repository": {"pullRequest": {"state": "OPEN", "headRefOid": HEAD_A, **pr_obj}}}})
            with mock.patch("subprocess.run", return_value=subprocess.CompletedProcess([], 0, payload, "")):
                with self.assertRaises(ValueError):
                    self.mod.fetch_pr_threads("gh", "LesserLasagna", "Crust", 42)


class DeliveryLeanReviewGuardTests(unittest.TestCase):
    def test_unaddressed_lean_review_enforces_trusted_header_markers(self):
        self.assertFalse(unaddressed_lean_review([], HEAD_A))
        self.assertTrue(
            unaddressed_lean_review(
                [trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->")],
                HEAD_A,
            )
        )
        self.assertTrue(
            unaddressed_lean_review(
                [
                    trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->"),
                    trusted_comment(f"<!-- crust-review-addressed:v1 head={HEAD_A} -->", assoc="NONE"),
                ],
                HEAD_A,
            )
        )
        self.assertFalse(
            unaddressed_lean_review(
                [
                    trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->"),
                    trusted_comment(f"<!-- crust-review-addressed:v1 head={HEAD_A} -->", assoc="OWNER"),
                ],
                HEAD_A,
            )
        )
        self.assertFalse(
            unaddressed_lean_review(
                [trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_B} status=findings -->")],
                HEAD_A,
            )
        )


class SharedForgeCommentsTests(unittest.TestCase):
    def test_forge_fetch_issue_comments_bounds_and_validates(self):
        with tempfile.TemporaryDirectory():
            forge = Forge("LesserLasagna/Crust", execute=lambda _cmd, timeout=30: (0, json.dumps([{"id": 1}] * 100)))
            with self.assertRaises(ValueError):
                forge.fetch_issue_comments(42)
            bad = Forge("LesserLasagna/Crust", execute=lambda _cmd, timeout=30: (0, json.dumps({"not": "a list"})))
            with self.assertRaises(ValueError):
                bad.fetch_issue_comments(42)
            ok = Forge("LesserLasagna/Crust", execute=lambda _cmd, timeout=30: (0, json.dumps([{"id": 1}])))
            self.assertEqual(len(ok.fetch_issue_comments(42)), 1)


if __name__ == "__main__":
    unittest.main()
