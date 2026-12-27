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
    def test_build_prompt_includes_standards_specs_and_bounded_diff(self):
        mod = load_module()
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "AGENTS.md").write_text("# Agents Rules\nNo unwrap.", encoding="utf-8")
            spec_dir = root / "openspec" / "specs" / "code-review"
            spec_dir.mkdir(parents=True)
            (spec_dir / "spec.md").write_text("# code-review\n### Requirement: Fallback", encoding="utf-8")

            big_diff = "diff --git a/foo.rs b/foo.rs\n" + ("+line\n" * 500)
            prompt = mod.build_review_prompt(
                repo_root=root,
                pr_number="219",
                pr_title="feat(ci): fallback to Claude Code",
                diff_text=big_diff,
                max_diff_chars=200,
            )

            self.assertIn("PR #219", prompt)
            self.assertIn("No unwrap.", prompt)
            self.assertIn("Standards", prompt)
            self.assertIn("Spec", prompt)
            self.assertIn("[diff truncated", prompt)

    def test_call_anthropic_posts_expected_payload_and_extracts_text(self):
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
            captured["url"] = req.full_url
            captured["headers"] = dict(req.header_items())
            captured["body"] = json.loads(req.data.decode("utf-8"))
            captured["timeout"] = timeout
            return FakeResponse(
                {
                    "content": [
                        {"type": "text", "text": "### Standards\n- Clean.\n\n### Spec\n- Matches OpenSpec."}
                    ]
                }
            )

        with mock.patch.object(mod.urllib.request, "urlopen", side_effect=fake_urlopen):
            review = mod.request_claude_review(
                api_key="test-key",
                model="claude-sonnet-4-20250514",
                prompt="Review this diff",
            )

        self.assertEqual(captured["url"], "https://api.anthropic.com/v1/messages")
        self.assertEqual(captured["headers"]["X-api-key"], "test-key")
        self.assertEqual(captured["body"]["model"], "claude-sonnet-4-20250514")
        self.assertIn("### Standards", review)

    def test_format_pr_comment_includes_head_sha_and_fallback_header(self):
        mod = load_module()
        comment = mod.format_pr_comment(
            head_sha="abc1234",
            model="claude-sonnet-4-20250514",
            review_body="No blocking findings.",
            reason="usage_limit",
        )
        self.assertIn("Claude Code Review (Fallback)", comment)
        self.assertIn("`abc1234`", comment)
        self.assertIn("`usage_limit`", comment)
        self.assertIn("No blocking findings.", comment)

    def test_main_requires_api_key_unless_dry_run_and_posts_comment(self):
        mod = load_module()
        with mock.patch.dict(os.environ, {}, clear=True):
            buf = io.StringIO()
            with mock.patch("sys.stderr", buf):
                rc = mod.main(["--pr", "219", "--repo", "LesserLasagna/Crust", "--head-sha", "abc1234"])
            self.assertEqual(rc, 2)
            self.assertIn("ANTHROPIC_API_KEY", buf.getvalue())

        posted = {}
        with (
            mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sk-ant-test"}, clear=False),
            mock.patch.object(mod, "fetch_pr_diff", return_value="diff --git a/a b/a\n+ok\n"),
            mock.patch.object(mod, "fetch_pr_title", return_value="feat: test"),
            mock.patch.object(mod, "request_claude_review", return_value="LGTM"),
            mock.patch.object(mod, "post_pr_comment", side_effect=lambda repo, pr, body: posted.update({"repo": repo, "pr": pr, "body": body})),
        ):
            rc = mod.main([
                "--pr", "219",
                "--repo", "LesserLasagna/Crust",
                "--head-sha", "abc1234",
                "--reason", "usage_limit",
            ])
        self.assertEqual(rc, 0)
        self.assertEqual(posted["repo"], "LesserLasagna/Crust")
        self.assertEqual(posted["pr"], "219")
        self.assertIn("LGTM", posted["body"])


if __name__ == "__main__":
    unittest.main()
