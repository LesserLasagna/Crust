"""Quality evidence must describe the real current commit, not numeric claims."""

import json
import hashlib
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
        self.env["FACTORY_EVIDENCE_DIR"] = str(self.directory / "evidence")
        key = hashlib.sha256(str(self.tree.resolve()).encode()).hexdigest()[:16]
        self.records = self.directory / "evidence" / f"LesserLasagna-Crust-1001-{key}"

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
        records = self.records
        value = json.loads((records / "code-quality.json").read_text())
        value["head"] = "b" * 40
        (records / "code-quality.json").write_text(json.dumps(value))
        self.assertNotEqual(self.quality("handoff").returncode, 0)

    def rejects_candidate_planted_records_and_evidence_inside_the_tree(self):
        self.assertEqual(self.quality("gate").returncode, 0)
        self.assertEqual(self.quality("score").returncode, 0)
        planted = self.tree / ".reports/factory/evidence/LesserLasagna-Crust-1001"
        planted.mkdir(parents=True)
        for path in self.records.glob("*.json"):
            (planted / path.name).write_bytes(path.read_bytes())
            path.unlink()
        self.assertNotEqual(self.quality("handoff").returncode, 0)
        self.env["FACTORY_EVIDENCE_DIR"] = str(self.tree / ".reports/evidence")
        result = self.quality("gate")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("outside", result.stderr)

    def rejects_unsandboxed_gate_and_failed_volume_cleanup(self):
        self.env["RUST_DEVCONTAINER"] = "1"
        result = self.quality("gate")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("unsandboxed", result.stderr)
        self.env.pop("RUST_DEVCONTAINER")
        (self.directory / "volume-cleanup-fail").touch()
        result = self.quality("gate")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("cleanup", result.stderr)
        self.assertFalse((self.records / "gate.json").exists())

    def runs_gate_with_private_disposable_caches_and_reports(self):
        self.gate.write_text(
            "#!/usr/bin/env python3\nimport json, os\nfrom pathlib import Path\n"
            f"Path({str(self.directory / 'gate-env.json')!r}).write_text(json.dumps(dict(os.environ)))\n"
            "print('gate: PASSED, every step ran')\n")
        volumes = []
        for _ in range(2):
            result = self.quality("gate")
            self.assertEqual(result.returncode, 0, result.stderr)
            env = json.loads((self.directory / "gate-env.json").read_text())
            volumes.append([env["RDC_CARGO_HOME_VOLUME"], env["RDC_GATE_TARGET_VOLUME"]])
            self.assertFalse(Path(env["RDC_REPORTS"]).exists())
            self.assertNotIn("GH_TOKEN", env)
            self.assertNotIn("FACTORY_API_KEY", env)
        self.assertNotEqual(volumes[0], volumes[1])
        calls = list(map(json.loads, (self.directory / "volume-calls.jsonl").read_text().splitlines()))
        self.assertEqual([call["argv"][3:] for call in calls], volumes)

    def rejects_escaped_raw_issue_body_in_scorer_results(self):
        issue = json.loads(self.issue.read_text())
        issue["body"] = 'Quoted "requirements" with a backslash \\ and non-ASCII: café, 日本語.'
        self.issue.write_text(json.dumps(issue))
        (self.directory / "mode").write_text("raw-issue")
        self.assertEqual(self.quality("gate").returncode, 0)
        result = self.quality("score")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("raw issue", result.stderr)
        self.assertFalse((self.records / "code-quality.json").exists())


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(FactoryQualityTests(name) for name in dir(FactoryQualityTests)
                             if name.startswith(("rejects_", "requires_", "runs_"))
                             and name in FactoryQualityTests.__dict__)
