"""Validate structured results through the factory evidence CLI."""

import json
from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
HEAD = "a" * 40


class FactoryEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name) / "result.json"

    def validate(self, value, kind="scorer", approval=False):
        self.path.write_text(value if isinstance(value, str) else json.dumps(value))
        return subprocess.run(
            ["python3", "-B", str(ROOT / "scripts/factory-evidence"), kind,
             str(self.path), "--repo", "LesserLasagna/Crust", "--issue", "10",
             "--slug", "issue-10", "--head", HEAD, "--stage", "score",
             "--scorer", "code-quality"] + (["--require-approve"] if approval else []),
            capture_output=True, text=True, timeout=10,
        )

    def scorer(self):
        return {"version": 1, "repository": "LesserLasagna/Crust", "issue": 10,
                "slug": "issue-10", "head": HEAD, "stage": "score",
                "scorer": "code-quality", "verdict": "approve", "score": 0.8,
                "evidence": ["src: verified requirement"], "findings": []}

    def accepts_exact_head_scorer_and_rejects_invalid_evidence(self):
        valid = self.scorer()
        result = self.validate(valid)
        self.assertEqual(result.returncode, 0, result.stderr)
        invalid = [
            {**valid, "head": "b" * 40},
            {**valid, "repository": "other/repo"},
            {**valid, "issue": True},
            {**valid, "slug": "different"},
            {**valid, "scorer": "spec-conformance"},
            {**valid, "score": 1.01}, {**valid, "score": -0.01},
            {**valid, "score": float("nan")}, {**valid, "score": float("inf")},
            {**valid, "score": "0.9"},
            {**valid, "evidence": []}, {**valid, "verified_gate": True},
            '{"version":1,"version":1}', "not json",
        ]
        for value in invalid:
            with self.subTest(value=value):
                self.assertNotEqual(self.validate(value).returncode, 0)
        oversized = json.dumps(valid).replace('"score": 0.8', '"score": 1' + "0" * 310)
        result = self.validate(oversized)
        self.assertEqual(result.returncode, 1)
        self.assertIn("blocked", result.stderr)
        self.assertNotIn("Traceback", result.stderr)

    def accepts_worker_paths_but_rejects_missing_or_escaped_files(self):
        valid = self.scorer()
        del valid["scorer"]
        del valid["score"]
        valid["files"] = ["openspec/changes/issue-10/proposal.md"]
        result = self.validate(valid, "worker")
        self.assertEqual(result.returncode, 0, result.stderr)
        for files in ([], ["../outside"], ["/etc/passwd"], [".git/config"], [1]):
            with self.subTest(files=files):
                self.assertNotEqual(self.validate({**valid, "files": files}, "worker").returncode, 0)

    def accepts_checkpoint_references_without_accepting_fabricated_success(self):
        valid = {key: value for key, value in self.scorer().items()
                 if key in ("version", "repository", "issue", "slug", "head", "stage")}
        valid.update(actor="maintainer", work_item="WI-010", base="b" * 40,
                     branch="feat/issue-10-issue-10", delivery_pr=40, metadata_pr=None,
                     attempts={"revision": 0, "main_refresh": 0}, evidence=[],
                     blocker=None, revision=1)
        result = self.validate(valid, "checkpoint")
        self.assertEqual(result.returncode, 0, result.stderr)
        for change in ({"gate_passed": True}, {"merged": True},
                       {"attempts": {"revision": 4, "main_refresh": 0}},
                       {"revision": True}, {"delivery_pr": True},
                       {"branch": "main"}, {"work_item": "../../outside"}):
            with self.subTest(change=change):
                self.assertNotEqual(
                    self.validate({**valid, **change}, "checkpoint").returncode, 0)

    def rejects_nonapprovals_and_accepts_the_exact_threshold(self):
        valid = self.scorer()
        self.assertEqual(self.validate(valid, approval=True).returncode, 0)
        self.assertEqual(self.validate({**valid, "score": 1.0}, approval=True).returncode, 0)
        for change in ({"score": 0.79}, {"verdict": "revise"}, {"verdict": "block"},
                       {"findings": ["unresolved"]}):
            with self.subTest(change=change):
                self.assertNotEqual(self.validate({**valid, **change}, approval=True).returncode, 0)


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(
        FactoryEvidenceTests(name) for name in dir(FactoryEvidenceTests)
        if name.startswith(("accepts_", "rejects_"))
    )


if __name__ == "__main__":
    unittest.main()
