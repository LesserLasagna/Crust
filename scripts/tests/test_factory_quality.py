"""Quality evidence must describe the real current commit, not numeric claims."""

import json
from pathlib import Path
import subprocess
import unittest

from test_factory_worker import FactoryWorkerTests, ROOT


class FactoryQualityTests(FactoryWorkerTests):
    def setUp(self):
        super().setUp()
        (self.tree / ".git/info/exclude").write_text("/.reports/\n")
        subprocess.run(["git", "-C", str(self.tree), "update-ref", "refs/remotes/origin/main", self.head],
                       check=True)
        self.gate = self.directory / "gate"
        self.gate.write_text("""#!/bin/sh
set -eu
mode=$(cat "$(dirname "$0")/gate-mode")
case "$mode" in
  pass) printf 'gate: PASSED, every step ran\\n' ;;
  missing) printf 'tests passed\\n' ;;
  incomplete) printf 'gate: INCOMPLETE\\n'; exit 3 ;;
  failure) printf 'gate: PASSED, every step ran\\n'; exit 1 ;;
esac
""")
        self.gate.chmod(0o755)
        (self.directory / "gate-mode").write_text("pass")
        self.env["FACTORY_GATE_CMD"] = str(self.gate)

    def quality(self, command):
        return subprocess.run(
            ["python3", "-B", str(ROOT / "scripts/factory-quality"), command,
             "--tree", str(self.tree), "--repo", "LesserLasagna/Crust", "--issue", "1001",
             "--slug", "issue-1001", "--wi", "WI-1001", "--issue-file", str(self.issue)],
            env=self.env, capture_output=True, text=True, timeout=20)

    def rejects_missing_incomplete_failed_and_changed_head_gate_runs(self):
        valid = self.quality("gate")
        self.assertEqual(valid.returncode, 0, valid.stderr)
        self.assertEqual(json.loads(valid.stdout)["head"], self.head)
        for mode in ("missing", "incomplete", "failure"):
            with self.subTest(mode=mode):
                (self.directory / "gate-mode").write_text(mode)
                result = self.quality("gate")
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("gate", result.stderr)
        tree = subprocess.check_output(["git", "-C", str(self.tree), "write-tree"], text=True).strip()
        commit = (f"tree {tree}\nparent {self.head}\nauthor Fixture <fixture@example.test> 0 +0000\n"
                  "committer Fixture <fixture@example.test> 0 +0000\n\nreplacement\n")
        replacement = subprocess.check_output(
            ["git", "-C", str(self.tree), "hash-object", "-t", "commit", "-w", "--stdin"],
            text=True, input=commit).strip()
        self.gate.write_text(
            f"#!/bin/sh\ngit update-ref refs/heads/main {replacement}\n"
            "printf 'gate: PASSED, every step ran\\n'\n")
        result = self.quality("gate")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("commit", result.stderr)

    def runs_two_independent_scorers_and_rejects_invalid_or_stale_records(self):
        self.assertEqual(self.quality("gate").returncode, 0)
        valid = self.quality("score")
        self.assertEqual(valid.returncode, 0, valid.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual([call["context"]["scorer"] for call in calls],
                         ["code-quality", "spec-conformance"])
        self.assertNotEqual(calls[0]["mounts"][0], calls[1]["mounts"][0])
        self.assertEqual(self.quality("handoff").returncode, 0)
        for mode in ("score=0.79", "score=1.01", "score=nan", "score=inf",
                     "scorer-revise", "scorer-finding", "stale", "missing"):
            with self.subTest(mode=mode):
                (self.directory / "mode").write_text(mode)
                self.assertNotEqual(self.quality("score").returncode, 0)
                self.assertNotEqual(self.quality("handoff").returncode, 0)
        (self.directory / "mode").write_text("score=1.0")
        self.assertEqual(self.quality("score").returncode, 0)
        self.assertEqual(self.quality("handoff").returncode, 0)
        records = self.tree / ".reports/factory/evidence/LesserLasagna-Crust-1001"
        value = json.loads((records / "code-quality.json").read_text())
        value["head"] = "b" * 40
        (records / "code-quality.json").write_text(json.dumps(value))
        self.assertNotEqual(self.quality("handoff").returncode, 0)


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(FactoryQualityTests(name) for name in dir(FactoryQualityTests)
                             if name.startswith(("rejects_", "requires_", "runs_"))
                             and name in FactoryQualityTests.__dict__)
