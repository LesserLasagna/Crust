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
    def test_build_prompt_uses_trusted_root_and_rejects_oversized_diff(self):
        mod = load_module()
        with tempfile.TemporaryDirectory() as tmp_trusted, tempfile.TemporaryDirectory() as tmp_pr:
            trusted = Path(tmp_trusted)
            pr_root = Path(tmp_pr)
            (trusted / "AGENTS.md").write_text("# Trusted Agents\nNo unwrap.", encoding="utf-8")
            (trusted / "docs").mkdir()
            (trusted / "docs" / "code-review.md").write_text("# Policy", encoding="utf-8")
            (pr_root / "AGENTS.md").write_text("UNTRUSTED OVERRIDE", encoding="utf-8")

            spec_dir = trusted / "openspec" / "specs" / "code-review"
            spec_dir.mkdir(parents=True)
            (spec_dir / "spec.md").write_text("# code-review\n### Requirement: Fallback", encoding="utf-8")

            pr_change = pr_root / "openspec" / "changes" / "c1"
            pr_change.mkdir(parents=True)
            (pr_change / "proposal.md").write_text("# Change Proposal", encoding="utf-8")

            prompt = mod.build_review_prompt(
                trusted_root=trusted,
                pr_root=pr_root,
                pr_number="219",
                pr_title="feat(ci): fallback",
                diff_text="diff --git a/foo.rs b/foo.rs\n+ok\n",
                changed_files=["openspec/changes/c1/proposal.md"],
            )
            self.assertIn("No unwrap.", prompt)
            self.assertNotIn("UNTRUSTED OVERRIDE", prompt)
            self.assertIn("# Change Proposal", prompt)

            oversized = "+" * (mod.MAX_DIFF_CHARS + 1)
            with self.assertRaises(ValueError):
                mod.build_review_prompt(
                    trusted_root=trusted,
                    pr_root=pr_root,
                    pr_number="219",
                    pr_title="feat(ci): fallback",
                    diff_text=oversized,
                    changed_files=[],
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
            captured["url"] = req.full_url
            captured["headers"] = dict(req.header_items())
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

    def test_main_requires_api_key_and_posts_comment(self):
        mod = load_module()
        with mock.patch.dict(os.environ, {}, clear=True):
            buf = io.StringIO()
            with mock.patch("sys.stderr", buf):
                rc = mod.main([
                    "--pr", "219",
                    "--repo", "LesserLasagna/Crust",
                    "--base-sha", "base123",
                    "--head-sha", "head456",
                    "--trusted-root", str(REPO_ROOT),
                ])
            self.assertEqual(rc, 2)
            self.assertIn("ANTHROPIC_API_KEY", buf.getvalue())

        posted = {}
        with (
            mock.patch.dict(os.environ, {"ANTHROPIC_API_KEY": "sk-ant-test"}, clear=False),
            mock.patch.object(mod, "fetch_commit_diff", return_value=("diff --git a/a b/a\n+ok\n", [])),
            mock.patch.object(mod, "fetch_pr_title", return_value="feat: test"),
            mock.patch.object(mod, "request_claude_review", return_value="LGTM"),
            mock.patch.object(mod, "post_pr_comment", side_effect=lambda repo, pr, body: posted.update({"repo": repo, "pr": pr, "body": body})),
        ):
            rc = mod.main([
                "--pr", "219",
                "--repo", "LesserLasagna/Crust",
                "--base-sha", "base123",
                "--head-sha", "head456",
                "--trusted-root", str(REPO_ROOT),
                "--reason", "usage_limit",
            ])
        self.assertEqual(rc, 0)
        self.assertEqual(posted["repo"], "LesserLasagna/Crust")
        self.assertEqual(posted["pr"], "219")
        self.assertIn("`head456`", posted["body"])
        self.assertIn("LGTM", posted["body"])


if __name__ == "__main__":
    unittest.main()
