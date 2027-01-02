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
import time
import unittest
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
LEAN_SCRIPT = REPO_ROOT / "scripts" / "pr-lean-review"
CHECK_SCRIPT = REPO_ROOT / "scripts" / "check-pr-comments"
sys.path.insert(0, str(REPO_ROOT / "scripts"))
from factorylib.delivery import Delivery  # noqa: E402
from factorylib.pr_review import unaddressed_lean_review  # noqa: E402
from factorylib.forge import Forge  # noqa: E402
from factorylib.process import LIMIT  # noqa: E402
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
BASE_A = "c" * 40
BASE_B = "d" * 40
PR_META = {
    "title": "feat(factory): test",
    "state": "OPEN",
    "headRefOid": HEAD_A,
    "baseRefName": "main",
    "baseRefOid": BASE_A,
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

    def test_resolve_claude_bin_returns_absolute_path_for_relative_override(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "fake-claude"
            exe.write_text("#!/bin/sh\n", encoding="utf-8")
            exe.chmod(0o755)
            prev = os.getcwd()
            try:
                os.chdir(tmp)
                resolved = self.mod.resolve_claude_bin("./fake-claude")
                self.assertIsNotNone(resolved)
                self.assertTrue(Path(str(resolved)).is_absolute())
                self.assertEqual(resolved, str(exe.absolute()))
            finally:
                os.chdir(prev)

    def test_refuses_invalid_pr_and_non_open_pr(self):
        with mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": sys.executable}, clear=False):
            self.assertEqual(self.mod.main(["abc"]), 2)
            with mock.patch.object(
                self.mod,
                "fetch_pr_meta",
                return_value={**PR_META, "state": "MERGED"},
            ):
                self.assertEqual(self.mod.main(["42"]), 2)

    def test_fetch_pr_meta_requests_base_and_head_fields_only(self):
        fake = subprocess.CompletedProcess([], 0, json.dumps(PR_META), "")
        with mock.patch("subprocess.run", return_value=fake) as run_mock:
            self.mod.fetch_pr_meta("gh", "LesserLasagna/Crust", 42)
        cmd = run_mock.call_args.args[0]
        json_idx = cmd.index("--json") + 1
        self.assertEqual(cmd[json_idx], "title,state,headRefOid,baseRefName,baseRefOid")

    def test_diff_fetch_rejects_empty_or_oversized_without_posting(self):
        empty_forge = Forge("LesserLasagna/Crust", execute=lambda _cmd, timeout=60: (0, "  \n"))
        with self.assertRaises(ValueError):
            self.mod.fetch_pr_diff(empty_forge, 42)
        huge = "x" * (self.mod.MAX_DIFF_CHARS + 1)
        huge_forge = Forge("LesserLasagna/Crust", execute=lambda _cmd, timeout=60: (0, huge))
        with self.assertRaises(ValueError):
            self.mod.fetch_pr_diff(huge_forge, 42)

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

    def test_idempotency_checks_comparison_base_and_ignores_untrusted_or_quoted_markers(self):
        untrusted_and_quoted = [
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=clean -->", assoc="NONE"),
            trusted_comment(f"quoted:\n<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=clean -->", assoc="OWNER"),
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=clean -->", assoc="OWNER"),
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->", assoc="OWNER"),
        ]
        self.assertFalse(self.mod.has_review_for_comparison(untrusted_and_quoted, HEAD_A, BASE_A))

        already = [trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=clean -->\nok")]
        self.assertTrue(self.mod.has_review_for_comparison(already, HEAD_A, BASE_A))

    def test_retarget_during_review_refuses_stale_post(self):
        retargeted = {**PR_META, "baseRefOid": BASE_B}
        with (
            mock.patch.dict(os.environ, {"FACTORY_CLAUDE_BIN": sys.executable}, clear=False),
            mock.patch.object(self.mod, "fetch_pr_meta", side_effect=[PR_META, retargeted]),
            mock.patch.object(Forge, "fetch_issue_comments", return_value=[]),
            mock.patch.object(self.mod, "fetch_pr_diff", return_value=SAMPLE_DIFF),
            mock.patch.object(self.mod, "run_claude", return_value="Verdict: CLEAN"),
            mock.patch.object(self.mod, "post_comment") as post_mock,
        ):
            self.assertEqual(self.mod.main(["42"]), 1)
            post_mock.assert_not_called()

    def test_verdict_classification_requires_sole_final_line(self):
        self.assertEqual(self.mod.classify_verdict("### Summary\nNo issues.\nVerdict: CLEAN"), "clean")
        self.assertEqual(self.mod.classify_verdict("### Findings\nfoo.rs:1\nVerdict: FINDINGS"), "findings")
        self.assertEqual(self.mod.classify_verdict("Verdict: CLEAN\n\nBlocking finding below!"), "findings")
        self.assertEqual(self.mod.classify_verdict("Verdict: FINDINGS\nVerdict: CLEAN"), "findings")
        self.assertEqual(self.mod.classify_verdict("No explicit verdict line"), "findings")
        self.assertEqual(self.mod.classify_verdict(""), "findings")

    def test_run_claude_sends_prompt_on_stdin_isolated_and_strips_shared_secrets(self):
        observed: dict[str, object] = {}

        def fake_run(cmd, **kwargs):
            observed["cmd"] = cmd
            observed["input"] = kwargs["input"]
            observed["cwd"] = kwargs["cwd"]
            observed["cwd_entries"] = os.listdir(kwargs["cwd"])
            observed["env"] = kwargs["env"]
            return subprocess.CompletedProcess(cmd, 0, "Verdict: CLEAN\n", "")

        secret_env = {key: "secret" for key in SECRETS}
        secret_env["ANTHROPIC_API_KEY"] = "keep"
        utf8_prompt = "review " + ("é" * 50_000)
        with (
            mock.patch.dict(os.environ, secret_env, clear=False),
            mock.patch("subprocess.run", side_effect=fake_run),
        ):
            result = self.mod.run_claude("/usr/bin/claude", model="opus", prompt=utf8_prompt, timeout=60)

        self.assertEqual(result, "Verdict: CLEAN")
        self.assertEqual(
            observed["cmd"],
            [
                "/usr/bin/claude",
                "--model",
                "opus",
                "--permission-mode",
                "plan",
                "--tools",
                "",
                "--strict-mcp-config",
                "--mcp-config",
                '{"mcpServers":{}}',
                "--setting-sources",
                "user",
                "-p",
            ],
        )
        self.assertEqual(observed["input"], utf8_prompt)
        self.assertEqual(observed["cwd_entries"], [])
        self.assertNotEqual(Path(str(observed["cwd"])).resolve(), REPO_ROOT.resolve())
        env = observed["env"]
        assert isinstance(env, dict)
        for key in SECRETS:
            self.assertNotIn(key, env)
        self.assertEqual(env["ANTHROPIC_API_KEY"], "keep")

    def test_dry_run_and_posting_include_base_and_diff_without_ai_attribution(self):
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
            self.assertIn(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=clean -->", out.getvalue())
            self.assertIn("fn ok() {}", run_mock.call_args.kwargs["prompt"])
            self.assertNotIn("Co-Authored-By", out.getvalue())
            post_mock.assert_not_called()

            self.assertEqual(self.mod.main(["42"]), 0)
            post_mock.assert_called_once()

    def test_concurrent_case_variant_runs_publish_at_most_once_and_lock_times_out(self):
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
                time.sleep(0.15)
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
            t1 = threading.Thread(target=lambda: results.append(self.mod.main(["42", "--repo", "LesserLasagna/Crust"])))
            t2 = threading.Thread(target=lambda: results.append(self.mod.main(["42", "--repo", "lesserlasagna/crust"])))
            t1.start()
            self.assertTrue(first_entered.wait(timeout=5))
            t2.start()
            t1.join(timeout=10)
            t2.join(timeout=10)

        self.assertEqual(results, [0, 0])
        self.assertEqual(len(stored_comments), 1)

        with self.mod.review_lock("LesserLasagna/Crust", 99, HEAD_A, BASE_A):
            with (
                mock.patch.object(self.mod, "LOCK_WAIT_SECONDS", 0.05),
                self.assertRaises(RuntimeError),
            ):
                with self.mod.review_lock("lesserlasagna/crust", 99, HEAD_A, BASE_A):
                    pass

    def test_justfile_preserves_hash_prefixed_pr_numbers(self):
        justfile = (REPO_ROOT / "justfile").read_text(encoding="utf-8")
        self.assertIn('[positional-arguments]\nlean-review pr *args:\n    scripts/pr-lean-review "$@"', justfile)
        self.assertIn('[positional-arguments]\ncheck-pr-comments pr *args:\n    scripts/check-pr-comments "$@"', justfile)

    def test_build_prompt_uses_dynamic_fence_longer_than_diff_backticks(self):
        prompt = self.mod.build_prompt(
            pr_number=42,
            pr_title="test fence",
            base_ref="main",
            base_sha=BASE_A,
            head_sha=HEAD_A,
            diff_text="+```markdown\n+hello\n+```",
        )
        self.assertIn("````diff\n+```markdown\n+hello\n+```\n````", prompt)


class CheckPrCommentsTests(unittest.TestCase):
    def setUp(self):
        self.mod = load_script("check_pr_comments", CHECK_SCRIPT)

    def test_query_requests_only_first_thread_comment(self):
        from factorylib.pr_review import PR_THREADS_GRAPHQL_QUERY

        self.assertIn("comments(first: 1)", PR_THREADS_GRAPHQL_QUERY)
        self.assertNotIn("comments(first: 10)", PR_THREADS_GRAPHQL_QUERY)

    def test_clean_pr_and_superseded_head_findings_pass(self):
        threads = [{"id": "t1", "isResolved": True, "isOutdated": False, "path": "a.rs", "line": 1, "comments": {"nodes": []}}]
        comments = [
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_B} base={BASE_A} status=findings -->\nold", url="https://x/1"),
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=clean -->\nok", url="https://x/2"),
        ]
        res = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_A,
            review_decision="APPROVED",
            threads=threads,
            issue_comments=comments,
            require_lean_review=True,
        )
        self.assertTrue(res["ok"])
        self.assertEqual(res["lean_review_status"], "clean")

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
            base_sha=BASE_A,
            review_decision=None,
            threads=[],
            issue_comments=comments,
        )
        self.assertFalse(res["ok"])
        self.assertEqual([i["kind"] for i in res["unaddressed_comments"]], ["lean_review_findings"])

    def test_fallback_head_binding_missing_heading_and_empty_section(self):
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
        self.assertTrue(
            self.mod.evaluate_pr_comments(
                pr_number=42,
                head_sha=HEAD_A,
                base_sha=BASE_A,
                review_decision=None,
                threads=[],
                issue_comments=stale_metadata_matching_prose,
            )["ok"]
        )

        missing_heading = [
            trusted_comment(
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n\n"
                f"### Findings\n- data loss bug\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/missing",
            )
        ]
        self.assertFalse(
            self.mod.evaluate_pr_comments(
                pr_number=42,
                head_sha=HEAD_A,
                base_sha=BASE_A,
                review_decision=None,
                threads=[],
                issue_comments=missing_heading,
            )["ok"]
        )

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
        self.assertFalse(
            self.mod.evaluate_pr_comments(
                pr_number=42,
                head_sha=HEAD_A,
                base_sha=BASE_A,
                review_decision=None,
                threads=[],
                issue_comments=empty_adjacent,
            )["ok"]
        )

        explanatory_clean = [
            trusted_comment(
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n\n"
                f"### Blocking Findings\nNone. No blocking findings were identified.\n\n"
                f"Verdict: CLEAN\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/clean-prose",
            )
        ]
        self.assertTrue(
            self.mod.evaluate_pr_comments(
                pr_number=42,
                head_sha=HEAD_A,
                base_sha=BASE_A,
                review_decision=None,
                threads=[],
                issue_comments=explanatory_clean,
            )["ok"]
        )

        marked_clean = [
            trusted_comment(
                f"<!-- crust-claude-fallback:v1 head={HEAD_A} status=clean -->\n"
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n\n"
                f"### Blocking Findings\nNone. No blocking findings were identified.\n\n"
                f"Verdict: CLEAN\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/marked-clean",
            )
        ]
        self.assertTrue(
            self.mod.evaluate_pr_comments(
                pr_number=42,
                head_sha=HEAD_A,
                base_sha=BASE_A,
                review_decision=None,
                threads=[],
                issue_comments=marked_clean,
            )["ok"]
        )

        contradictory_clean = [
            trusted_comment(
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n\n"
                f"### Blocking Findings\nNone, except foo.rs:12 panics.\n\n"
                f"Verdict: CLEAN\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/contrast",
            )
        ]
        self.assertFalse(
            self.mod.evaluate_pr_comments(
                pr_number=42,
                head_sha=HEAD_A,
                base_sha=BASE_A,
                review_decision=None,
                threads=[],
                issue_comments=contradictory_clean,
            )["ok"]
        )

        marked_findings = [
            trusted_comment(
                f"<!-- crust-claude-fallback:v1 head={HEAD_A} status=findings -->\n"
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n\n"
                f"### Blocking Findings\nNone.\n\n"
                f"Verdict: CLEAN\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/marked-findings",
            )
        ]
        self.assertFalse(
            self.mod.evaluate_pr_comments(
                pr_number=42,
                head_sha=HEAD_A,
                base_sha=BASE_A,
                review_decision=None,
                threads=[],
                issue_comments=marked_findings,
            )["ok"]
        )

        verdict_findings = [
            trusted_comment(
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n\n"
                f"### Blocking Findings\nNone.\n\n"
                f"Verdict: FINDINGS\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/verdict-findings",
            )
        ]
        self.assertFalse(
            self.mod.evaluate_pr_comments(
                pr_number=42,
                head_sha=HEAD_A,
                base_sha=BASE_A,
                review_decision=None,
                threads=[],
                issue_comments=verdict_findings,
            )["ok"]
        )

    def test_addressed_legacy_findings_do_not_satisfy_required_comparison_review(self):
        addressed_legacy = [
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->", url="https://x/legacy"),
            trusted_comment(f"<!-- crust-review-addressed:v1 head={HEAD_A} -->", assoc="OWNER", url="https://x/ack"),
        ]
        res_required = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_A,
            review_decision=None,
            threads=[],
            issue_comments=addressed_legacy,
            require_lean_review=True,
        )
        self.assertFalse(res_required["ok"])
        self.assertEqual([i["kind"] for i in res_required["unaddressed_comments"]], ["missing_lean_review"])
        self.assertIsNone(res_required["lean_review_status"])

        res_optional = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_A,
            review_decision=None,
            threads=[],
            issue_comments=addressed_legacy,
            require_lean_review=False,
        )
        self.assertTrue(res_optional["ok"])

        fallback_rerun_clean = [
            trusted_comment(
                f"<!-- crust-claude-fallback:v1 head={HEAD_A} status=findings -->\n"
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n\n"
                f"### Blocking Findings\n- bug\n\nVerdict: FINDINGS\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/fb-1",
            ),
            trusted_comment(
                f"<!-- crust-claude-fallback:v1 head={HEAD_A} status=clean -->\n"
                f"## Claude Automated Review (Fallback)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n\n"
                f"### Blocking Findings\nNone.\n\nVerdict: CLEAN\n",
                login="github-actions[bot]",
                assoc="NONE",
                url="https://x/fb-2",
            ),
        ]
        self.assertTrue(
            self.mod.evaluate_pr_comments(
                pr_number=42,
                head_sha=HEAD_A,
                base_sha=BASE_A,
                review_decision=None,
                threads=[],
                issue_comments=fallback_rerun_clean,
            )["ok"]
        )

    def test_findings_on_older_base_stay_blocking_when_base_moves(self):
        older_findings = [
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->", url="https://x/old"),
        ]
        self.assertTrue(unaddressed_lean_review(older_findings, HEAD_A, BASE_B))

        res_opt = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_B,
            review_decision=None,
            threads=[],
            issue_comments=older_findings,
            require_lean_review=False,
        )
        self.assertFalse(res_opt["ok"])
        self.assertEqual([i["kind"] for i in res_opt["unaddressed_comments"]], ["lean_review_findings"])

        res_req = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_B,
            review_decision=None,
            threads=[],
            issue_comments=older_findings,
            require_lean_review=True,
        )
        self.assertFalse(res_req["ok"])
        self.assertEqual(
            [i["kind"] for i in res_req["unaddressed_comments"]],
            ["missing_lean_review", "lean_review_findings"],
        )

        cleared_by_exact_clean = [
            *older_findings,
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=clean -->", url="https://x/new"),
        ]
        self.assertFalse(unaddressed_lean_review(cleared_by_exact_clean, HEAD_A, BASE_B))
        res_clean = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_B,
            review_decision=None,
            threads=[],
            issue_comments=cleared_by_exact_clean,
            require_lean_review=True,
        )
        self.assertTrue(res_clean["ok"])
        self.assertEqual(res_clean["lean_review_status"], "clean")

        cleared_by_ack = [
            *older_findings,
            trusted_comment(f"<!-- crust-review-addressed:v1 head={HEAD_A} -->", assoc="OWNER", url="https://x/ack"),
        ]
        self.assertFalse(unaddressed_lean_review(cleared_by_ack, HEAD_A, BASE_B))
        res_ack_opt = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_B,
            review_decision=None,
            threads=[],
            issue_comments=cleared_by_ack,
            require_lean_review=False,
        )
        self.assertTrue(res_ack_opt["ok"])
        res_ack_req = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_B,
            review_decision=None,
            threads=[],
            issue_comments=cleared_by_ack,
            require_lean_review=True,
        )
        self.assertFalse(res_ack_req["ok"])
        self.assertEqual([i["kind"] for i in res_ack_req["unaddressed_comments"]], ["missing_lean_review"])

    def test_checker_fails_closed_when_head_or_base_moves_during_check(self):
        before = ({"state": "OPEN", "headRefOid": HEAD_A, "baseRefOid": BASE_A, "reviewDecision": None}, [])
        after_head = ({"state": "OPEN", "headRefOid": HEAD_B, "baseRefOid": BASE_A, "reviewDecision": None}, [])
        after_base = ({"state": "OPEN", "headRefOid": HEAD_A, "baseRefOid": BASE_B, "reviewDecision": None}, [])
        with (
            mock.patch.object(self.mod, "fetch_pr_threads", side_effect=[before, after_head]),
            mock.patch.object(Forge, "fetch_issue_comments", return_value=[]),
        ):
            self.assertEqual(self.mod.main(["42"]), 2)
        with (
            mock.patch.object(self.mod, "fetch_pr_threads", side_effect=[before, after_base]),
            mock.patch.object(Forge, "fetch_issue_comments", return_value=[]),
        ):
            self.assertEqual(self.mod.main(["42"]), 2)

    def test_checker_uses_final_read_threads_and_review_decision(self):
        before = ({"state": "OPEN", "headRefOid": HEAD_A, "baseRefOid": BASE_A, "reviewDecision": None}, [])
        late_thread = [
            {
                "id": "t2",
                "isResolved": False,
                "isOutdated": False,
                "path": "a.rs",
                "line": 2,
                "comments": {"nodes": [{"author": {"login": "rev"}, "url": "https://x/t2", "body": "fix this"}]},
            }
        ]
        after_thread = ({"state": "OPEN", "headRefOid": HEAD_A, "baseRefOid": BASE_A, "reviewDecision": None}, late_thread)
        after_decision = (
            {"state": "OPEN", "headRefOid": HEAD_A, "baseRefOid": BASE_A, "reviewDecision": "CHANGES_REQUESTED"},
            [],
        )
        with (
            mock.patch.object(self.mod, "fetch_pr_threads", side_effect=[before, after_thread]),
            mock.patch.object(Forge, "fetch_issue_comments", return_value=[]),
            mock.patch("sys.stderr", io.StringIO()),
        ):
            self.assertEqual(self.mod.main(["42"]), 1)
        with (
            mock.patch.object(self.mod, "fetch_pr_threads", side_effect=[before, after_decision]),
            mock.patch.object(Forge, "fetch_issue_comments", return_value=[]),
            mock.patch("sys.stderr", io.StringIO()),
        ):
            self.assertEqual(self.mod.main(["42"]), 1)

    def test_base_sha_scoping_and_legacy_baseless_markers(self):
        other_base_clean = [
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->", url="https://x/1"),
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=clean -->", url="https://x/2"),
        ]
        res = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_A,
            review_decision=None,
            threads=[],
            issue_comments=other_base_clean,
        )
        self.assertFalse(res["ok"])
        self.assertEqual([i["kind"] for i in res["unaddressed_comments"]], ["lean_review_findings"])

        legacy_findings = [
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=findings -->", url="https://x/legacy"),
        ]
        res_legacy_findings = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_A,
            review_decision=None,
            threads=[],
            issue_comments=legacy_findings,
        )
        self.assertFalse(res_legacy_findings["ok"])

        legacy_clean_cannot_clear = [
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->", url="https://x/1"),
            trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} status=clean -->", url="https://x/2"),
        ]
        res_legacy_clean = self.mod.evaluate_pr_comments(
            pr_number=42,
            head_sha=HEAD_A,
            base_sha=BASE_A,
            review_decision=None,
            threads=[],
            issue_comments=legacy_clean_cannot_clear,
        )
        self.assertFalse(res_legacy_clean["ok"])

    def test_thread_validation_uses_shared_fail_closed_contract(self):
        bad_payloads = [
            {"reviewThreads": {"nodes": []}},
            {"reviewThreads": {"pageInfo": {"hasNextPage": False}}},
            {"reviewThreads": {"pageInfo": {"hasNextPage": False}, "nodes": ["bad"]}},
            {"reviewThreads": {"pageInfo": {"hasNextPage": True}, "nodes": []}},
        ]
        for pr_obj in bad_payloads:
            payload = json.dumps({"data": {"repository": {"pullRequest": {"state": "OPEN", "headRefOid": HEAD_A, **pr_obj}}}})
            forge = Forge("LesserLasagna/Crust", execute=lambda _cmd, timeout=30, p=payload: (0, p))
            with self.assertRaises(ValueError):
                self.mod.fetch_pr_threads(forge, 42)


class DeliveryLeanReviewGuardTests(unittest.TestCase):
    def test_unaddressed_lean_review_enforces_trusted_header_markers(self):
        self.assertFalse(unaddressed_lean_review([], HEAD_A, BASE_A))
        self.assertTrue(
            unaddressed_lean_review(
                [trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->")],
                HEAD_A,
                BASE_A,
            )
        )
        self.assertTrue(
            unaddressed_lean_review(
                [
                    trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->"),
                    trusted_comment(f"<!-- crust-review-addressed:v1 head={HEAD_A} -->", assoc="NONE"),
                ],
                HEAD_A,
                BASE_A,
            )
        )
        self.assertFalse(
            unaddressed_lean_review(
                [
                    trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->"),
                    trusted_comment(f"<!-- crust-review-addressed:v1 head={HEAD_A} -->", assoc="OWNER"),
                ],
                HEAD_A,
                BASE_A,
            )
        )
        self.assertTrue(
            unaddressed_lean_review(
                [
                    trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->"),
                    trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_B} status=clean -->"),
                ],
                HEAD_A,
                BASE_A,
            )
        )

    def test_delivery_merge_does_not_persist_verified_on_late_lean_review_blocker(self):
        saves: list[dict[str, object]] = []
        publishes = 0

        class FakeQuality:
            def handoff(self):
                pass

        class FakeForge:
            repository = "LesserLasagna/Crust"

            def read(self, *args):
                return {
                    "headRefOid": HEAD_A,
                    "baseRefName": "main",
                    "baseRefOid": BASE_A,
                    "isDraft": False,
                    "state": "OPEN",
                    "closingIssuesReferences": [],
                    "reviewDecision": None,
                    "mergeStateStatus": "CLEAN",
                }

            def fetch_issue_comments(self, _pr_number):
                return [
                    trusted_comment(f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->"),
                ]

        class FakeController:
            def __init__(self):
                self.state: dict[str, object] = {"work_item": "WI-999", "slug": "test", "head": HEAD_A}
                self.repository = "LesserLasagna/Crust"
                self.forge = FakeForge()

            def git(self, *args):
                if args == ("rev-parse", "origin/main"):
                    return BASE_A
                raise AssertionError(f"unexpected git call: {args}")

            def quality(self):
                return FakeQuality()

            def save(self):
                saves.append(dict(self.state))

            def publish(self):
                nonlocal publishes
                publishes += 1

        ctrl = FakeController()
        delivery = Delivery(ctrl, {"number": 239})
        with (
            mock.patch.object(delivery, "refresh", return_value=False),
            mock.patch.object(delivery, "wait", return_value=(BASE_A, False)),
            mock.patch.object(delivery, "atomic_merge") as atomic_mock,
        ):
            with self.assertRaisesRegex(ValueError, "unaddressed Claude lean-review findings"):
                delivery.merge("feat/test", {"number": 257, "state": "OPEN"}, "impl_pr", "implementation")
        self.assertNotIn("verified", ctrl.state)
        self.assertEqual(publishes, 1)  # only the initial PR identity publish before the loop
        self.assertTrue(all("verified" not in snapshot for snapshot in saves))
        atomic_mock.assert_not_called()


class SharedForgeHelpersTests(unittest.TestCase):
    def test_pr_review_dependabot_and_lean_finding_helpers(self):
        from factorylib.pr_review import (
            dependabot_rebase_state,
            extract_lean_review_findings,
            format_conflict_notice_comment,
            format_dependabot_rebase_comment,
            format_dependabot_review_comment,
            has_conflict_notice,
            has_dependabot_review_trigger,
            is_dependabot_author,
            latest_fallback_review,
        )

        self.assertTrue(is_dependabot_author({"is_bot": True, "login": "app/dependabot"}))
        self.assertFalse(is_dependabot_author({"is_bot": False, "login": "app/dependabot"}))
        self.assertTrue(is_dependabot_author({"__typename": "Bot", "login": "dependabot"}))
        self.assertTrue(is_dependabot_author({"__typename": "Bot", "login": "dependabot[bot]"}))
        self.assertTrue(is_dependabot_author({"type": "Bot", "login": "dependabot[bot]"}))
        self.assertFalse(is_dependabot_author({"__typename": "User", "login": "dependabot[bot]"}))
        self.assertFalse(is_dependabot_author({"__typename": "Bot", "login": "other[bot]"}))

        rev_comments = [trusted_comment(format_dependabot_review_comment(HEAD_A))]
        self.assertTrue(has_dependabot_review_trigger(rev_comments, HEAD_A))
        self.assertFalse(has_dependabot_review_trigger(
            [trusted_comment(format_dependabot_review_comment(HEAD_A), assoc="NONE")], HEAD_A
        ))

        reb_comments = [
            trusted_comment(format_dependabot_rebase_comment(HEAD_A, BASE_A)),
            trusted_comment(format_dependabot_rebase_comment(HEAD_A, BASE_B)),
        ]
        self.assertEqual(dependabot_rebase_state(reb_comments, HEAD_A, BASE_A), (True, 2))
        self.assertEqual(dependabot_rebase_state(reb_comments, HEAD_A, "f" * 40), (False, 2))

        conf_comments = [trusted_comment(format_conflict_notice_comment(HEAD_A, BASE_A))]
        self.assertTrue(has_conflict_notice(conf_comments, HEAD_A))
        self.assertFalse(has_conflict_notice(conf_comments, BASE_B))

        lean_comments = [
            trusted_comment(
                f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->\n"
                "## Lean Review (`opus`)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n"
                f"- **Base commit**: `{BASE_A}`\n"
                "- **Status**: `findings`\n\n"
                "- **F1**: Fix boundary check\x07\n"
                "- **F2**: Add regression test\n"
                "Verdict: FINDINGS"
            )
        ]
        findings = extract_lean_review_findings(lean_comments, HEAD_A, BASE_A)
        self.assertEqual(findings, ["**F1**: Fix boundary check", "**F2**: Add regression test"])
        # Prose-only findings after real pr-lean-review envelope must be preserved (Droid #3)
        prose_comments = [
            trusted_comment(
                f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->\n"
                "## Lean Review (`opus`)\n\n"
                f"- **Head commit**: `{HEAD_A}`\n"
                f"- **Base commit**: `{BASE_A}`\n"
                "- **Status**: `findings`\n\n"
                "Null check missing in parser.py line 42 before indexing.\n"
                "Verdict: FINDINGS"
            )
        ]
        self.assertEqual(
            extract_lean_review_findings(prose_comments, HEAD_A, BASE_A),
            ["Null check missing in parser.py line 42 before indexing."],
        )
        self.assertEqual(
            extract_lean_review_findings(
                lean_comments + [trusted_comment(f"<!-- crust-review-addressed:v1 head={HEAD_A} -->")],
                HEAD_A,
                BASE_A,
            ),
            [],
        )

        fb_clean = {
            "author_association": "NONE",
            "user": {"login": "github-actions[bot]"},
            "body": (
                f"<!-- crust-claude-fallback:v1 head={HEAD_A} status=clean -->\n"
                "### Standards\nOK.\n### Spec\nOK.\n### Blocking Findings\nNone.\nVerdict: CLEAN"
            ),
        }
        self.assertEqual(latest_fallback_review([fb_clean], HEAD_A)[1], False)

    def test_extract_lean_review_findings_preserves_mixed_heading_and_prose(self):
        from factorylib.pr_review import extract_lean_review_findings

        body = (
            f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->\n"
            "### Blocking Findings\n\n"
            "### Missing base validation\n"
            "scripts/factorylib/in_review.py:42 fails when baseRefOid is empty.\n"
            "Return ValueError before merging.\n\n"
            "- Second bullet issue\n"
            "With follow-up detail at line 99.\n"
            "Verdict: FINDINGS"
        )
        findings = extract_lean_review_findings([trusted_comment(body)], HEAD_A, BASE_A)
        self.assertTrue(any("in_review.py:42" in item and "Missing base validation" in item for item in findings))
        self.assertTrue(any("Second bullet issue" in item and "line 99" in item for item in findings))
        # Introductory prose and wrapper headings must not exhaust the 12-item finding budget (Droid b94ab33 #4)
        many = "\n".join(f"- Finding #{i}: fix file_{i}.py:{i}" for i in range(1, 13))
        padded = (
            f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->\n"
            "Intro paragraph one.\n\nIntro paragraph two.\n\n"
            "### Blocking Findings\n\n"
            f"{many}\nVerdict: FINDINGS"
        )
        many_findings = extract_lean_review_findings([trusted_comment(padded)], HEAD_A, BASE_A)
        self.assertEqual(len(many_findings), 12)
        self.assertIn("Finding #12", many_findings[-1])
        self.assertFalse(any("Intro paragraph" in item for item in many_findings))
        # Actionable prose is preserved after structured findings when budget remains (Droid 42caabf #4)
        mixed_short = (
            f"<!-- crust-lean-review:v1 head={HEAD_A} base={BASE_A} status=findings -->\n"
            "Standalone bug in scripts/a.py:9 drops errors.\n\n"
            "- Bullet bug in scripts/b.py:4.\nVerdict: FINDINGS"
        )
        short_findings = extract_lean_review_findings([trusted_comment(mixed_short)], HEAD_A, BASE_A)
        self.assertEqual(len(short_findings), 2)
        self.assertIn("scripts/b.py:4", short_findings[0])
        self.assertIn("scripts/a.py:9", short_findings[1])

    def test_forge_fetch_issue_comments_and_pr_diff_raw(self):
        forge_full = Forge("LesserLasagna/Crust", execute=lambda _cmd, timeout=30: (0, json.dumps([{"id": 1}] * 100)))
        with self.assertRaises(ValueError):
            forge_full.fetch_issue_comments(42)
        forge_bad = Forge("LesserLasagna/Crust", execute=lambda _cmd, timeout=30: (0, json.dumps({"not": "a list"})))
        with self.assertRaises(ValueError):
            forge_bad.fetch_issue_comments(42)
        forge_diff = Forge("LesserLasagna/Crust", execute=lambda _cmd, timeout=60: (0, SAMPLE_DIFF))
        self.assertEqual(forge_diff.fetch_pr_diff_raw(42), SAMPLE_DIFF)
        forge_err = Forge("LesserLasagna/Crust", execute=lambda _cmd, timeout=60: (1, ""))
        with self.assertRaises(ValueError):
            forge_err.fetch_pr_diff_raw(42)

        with tempfile.TemporaryDirectory() as tmp:
            fake_gh = Path(tmp) / "fake-gh"
            fake_gh.write_text(
                f"#!{sys.executable}\n"
                "import os, sys\n"
                "mode = os.environ.get('FAKE_GH_MODE', 'mixed')\n"
                "if mode == 'mixed':\n"
                "    sys.stderr.buffer.write(b'HTTP/2 200 diagnostic stderr\\n')\n"
                "    sys.stdout.buffer.write(b'-value\\r\\n+value\\n')\n"
                "elif mode == 'big_stdout':\n"
                f"    sys.stdout.buffer.write(b'x' * {LIMIT + 1})\n"
                "elif mode == 'big_stderr':\n"
                f"    sys.stderr.buffer.write(b'e' * {LIMIT + 1})\n",
                encoding="utf-8",
            )
            fake_gh.chmod(0o755)
            with mock.patch.dict(os.environ, {"FACTORY_GH_BIN": str(fake_gh), "FAKE_GH_MODE": "mixed"}, clear=False):
                self.assertEqual(Forge("LesserLasagna/Crust").fetch_pr_diff_raw(42), "-value\r\n+value\n")
            with mock.patch.dict(os.environ, {"FACTORY_GH_BIN": str(fake_gh), "FAKE_GH_MODE": "big_stdout"}, clear=False):
                with self.assertRaisesRegex(ValueError, "exceeds 1 MiB"):
                    Forge("LesserLasagna/Crust").fetch_pr_diff_raw(42)
            with mock.patch.dict(os.environ, {"FACTORY_GH_BIN": str(fake_gh), "FAKE_GH_MODE": "big_stderr"}, clear=False):
                with self.assertRaisesRegex(ValueError, "exceeds 1 MiB"):
                    Forge("LesserLasagna/Crust").fetch_pr_diff_raw(42)


if __name__ == "__main__":
    unittest.main()
