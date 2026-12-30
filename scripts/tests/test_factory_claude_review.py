import importlib.machinery
import importlib.util
import io
import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPT_PATH = REPO_ROOT / "scripts" / "claude-review"


def load_module():
    loader = importlib.machinery.SourceFileLoader("claude_review", str(SCRIPT_PATH))
    spec = importlib.util.spec_from_loader("claude_review", loader)
    assert spec is not None
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


class ClaudeReviewTests(unittest.TestCase):
    def test_build_prompt_uses_trusted_root_only_and_rejects_oversized_diff(self):
        mod = load_module()
        with tempfile.TemporaryDirectory() as tmp_trusted:
            trusted = Path(tmp_trusted)
            (trusted / "AGENTS.md").write_text("# Trusted Agents\nNo unwrap.", encoding="utf-8")
            (trusted / "docs").mkdir()
            (trusted / "docs" / "code-review.md").write_text("# Policy", encoding="utf-8")

            spec_dir = trusted / "openspec" / "specs" / "code-review"
            spec_dir.mkdir(parents=True)
            (spec_dir / "spec.md").write_text("# code-review\n### Requirement: Fallback", encoding="utf-8")

            prompt = mod.build_review_prompt(
                trusted_root=trusted,
                pr_number="219",
                pr_title="feat(ci): fallback",
                diff_text="diff --git a/foo.rs b/foo.rs\n+ok\n",
            )
            self.assertIn("No unwrap.", prompt)
            self.assertIn("### Requirement: Fallback", prompt)
            self.assertIn("### Blocking Findings", prompt)
            self.assertIn("None.", prompt)

            oversized = "+" * (mod.MAX_DIFF_CHARS + 1)
            with self.assertRaises(ValueError):
                mod.build_review_prompt(
                    trusted_root=trusted,
                    pr_number="219",
                    pr_title="feat(ci): fallback",
                    diff_text=oversized,
                )

    def test_request_claude_review_rejects_max_tokens_truncation(self):
        mod = load_module()
        captured = {}

        class FakeResponse:
            def __init__(self, body: dict):
                self._raw = json.dumps(body).encode("utf-8")

            def read(self):
                return self._raw

            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

        def fake_urlopen(req, timeout=0):
            captured["body"] = json.loads(req.data.decode("utf-8"))
            return FakeResponse(
                {
                    "stop_reason": "end_turn",
                    "content": [{"type": "text", "text": "### Standards\n- Clean.\n\n### Spec\n- OK."}],
                }
            )

        with mock.patch.object(mod.urllib.request, "urlopen", side_effect=fake_urlopen):
            review = mod.request_claude_review(
                api_key="test-key",
                model=mod.DEFAULT_MODEL,
                prompt="Review this diff",
            )
        self.assertEqual(captured["body"]["model"], mod.DEFAULT_MODEL)
        self.assertIn("### Standards", review)

        with mock.patch.object(
            mod.urllib.request,
            "urlopen",
            return_value=FakeResponse({"stop_reason": "max_tokens", "content": [{"type": "text", "text": "cut"}]}),
        ):
            with self.assertRaises(RuntimeError):
                mod.request_claude_review(api_key="test-key", model=mod.DEFAULT_MODEL, prompt="Review")

    def test_main_verifies_head_sha_and_posts_comment(self):
        mod = load_module()
        with mock.patch.dict(os.environ, {}, clear=True):
            buf = io.StringIO()
            with mock.patch("sys.stderr", buf):
                rc = mod.main([
                    "--pr", "219",
                    "--repo", "LesserLasagna/Crust",
                    "--head-sha", "head456",
                    "--trusted-root", str(REPO_ROOT),
                ])
            self.assertEqual(rc, 2)
            self.assertIn("ANTHROPIC_API_KEY", buf.getvalue())

        with (
            mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sk-ant-test"}, clear=False),
            mock.patch.object(mod, "fetch_pr_meta", return_value=("feat: test", "other999")),
            mock.patch.object(mod, "fetch_pr_diff") as mock_diff,
            mock.patch.object(mod, "request_claude_review") as mock_req,
        ):
            rc = mod.main([
                "--pr", "219",
                "--repo", "LesserLasagna/Crust",
                "--head-sha", "head456",
                "--trusted-root", str(REPO_ROOT),
            ])
            self.assertEqual(rc, 1)
            mock_diff.assert_not_called()
            mock_req.assert_not_called()

        valid_clean = (
            "### Standards\n- OK.\n\n"
            "### Spec\n- OK.\n\n"
            "### Blocking Findings\nNone.\n\n"
            "Verdict: CLEAN"
        )
        posted = {}
        with (
            mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sk-ant-test"}, clear=False),
            mock.patch.object(mod, "fetch_pr_meta", return_value=("feat: test", "a" * 40)),
            mock.patch.object(mod, "fetch_pr_diff", return_value="diff --git a/a b/a\n+ok\n"),
            mock.patch.object(mod, "request_claude_review", return_value=valid_clean),
            mock.patch.object(mod, "post_pr_comment", side_effect=lambda repo, pr, body: posted.update({"repo": repo, "pr": pr, "body": body})),
        ):
            rc = mod.main([
                "--pr", "219",
                "--repo", "LesserLasagna/Crust",
                "--head-sha", "a" * 40,
                "--trusted-root", str(REPO_ROOT),
                "--reason", "usage_limit",
            ])
        self.assertEqual(rc, 0)
        self.assertEqual(posted["repo"], "LesserLasagna/Crust")
        self.assertEqual(posted["pr"], "219")
        self.assertTrue(posted["body"].startswith(f"<!-- crust-claude-fallback:v1 head={'a' * 40} status=clean -->\n"))
        self.assertIn(f"`{'a' * 40}`", posted["body"])

        valid_prose = (
            "### Standards\n- OK.\n\n"
            "### Spec\n- OK.\n\n"
            "### Blocking Findings\nNone. No blocking findings were identified.\n\n"
            "Verdict: CLEAN"
        )
        posted.clear()
        with (
            mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sk-ant-test"}, clear=False),
            mock.patch.object(mod, "fetch_pr_meta", return_value=("feat: test", "a" * 40)),
            mock.patch.object(mod, "fetch_pr_diff", return_value="diff --git a/a b/a\n+ok\n"),
            mock.patch.object(mod, "request_claude_review", return_value=valid_prose),
            mock.patch.object(mod, "post_pr_comment", side_effect=lambda repo, pr, body: posted.update({"repo": repo, "pr": pr, "body": body})),
        ):
            rc = mod.main([
                "--pr", "219",
                "--repo", "LesserLasagna/Crust",
                "--head-sha", "a" * 40,
                "--trusted-root", str(REPO_ROOT),
            ])
        self.assertEqual(rc, 0)
        self.assertTrue(posted["body"].startswith(f"<!-- crust-claude-fallback:v1 head={'a' * 40} status=clean -->\n"))

        valid_findings = (
            "### Standards\n- Missing doc comment.\n\n"
            "### Spec\n- OK.\n\n"
            "### Blocking Findings\n- foo.rs:12 panics on empty input.\n\n"
            "Verdict: FINDINGS"
        )
        posted.clear()
        with (
            mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sk-ant-test"}, clear=False),
            mock.patch.object(mod, "fetch_pr_meta", return_value=("feat: test", "a" * 40)),
            mock.patch.object(mod, "fetch_pr_diff", return_value="diff --git a/a b/a\n+ok\n"),
            mock.patch.object(mod, "request_claude_review", return_value=valid_findings),
            mock.patch.object(mod, "post_pr_comment", side_effect=lambda repo, pr, body: posted.update({"repo": repo, "pr": pr, "body": body})),
        ):
            rc = mod.main([
                "--pr", "219",
                "--repo", "LesserLasagna/Crust",
                "--head-sha", "a" * 40,
                "--trusted-root", str(REPO_ROOT),
            ])
        self.assertEqual(rc, 0)
        self.assertTrue(posted["body"].startswith(f"<!-- crust-claude-fallback:v1 head={'a' * 40} status=findings -->\n"))

        for bad_output in (
            "LGTM",
            "### Standards\n- OK.\n\n### Spec\n- OK.\n\n### Blocking Findings\n- real bug\n\nVerdict: CLEAN",
        ):
            with (
                mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sk-ant-test"}, clear=False),
                mock.patch.object(mod, "fetch_pr_meta", return_value=("feat: test", "a" * 40)),
                mock.patch.object(mod, "fetch_pr_diff", return_value="diff --git a/a b/a\n+ok\n"),
                mock.patch.object(mod, "request_claude_review", return_value=bad_output),
                mock.patch.object(mod, "post_pr_comment") as post_mock,
                mock.patch("sys.stderr", io.StringIO()),
            ):
                rc = mod.main([
                    "--pr", "219",
                    "--repo", "LesserLasagna/Crust",
                    "--head-sha", "a" * 40,
                    "--trusted-root", str(REPO_ROOT),
                ])
            self.assertEqual(rc, 1)
            post_mock.assert_not_called()


if __name__ == "__main__":
    unittest.main()
