"""Quality evidence must describe the real current commit, not numeric claims."""

import json
import os
import hashlib
from pathlib import Path
import subprocess
import sys
from unittest.mock import patch
import unittest

from test_factory_worker import FactoryWorkerTests, ROOT

sys.path.insert(0, str(ROOT / "scripts"))
from factorylib import quality as quality_module  # noqa: E402
from factorylib.contract import read_contract  # noqa: E402
from factorylib.quality import Quality  # noqa: E402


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
            f"#!/bin/sh\ngit -C {self.tree} update-ref refs/heads/main {replacement}\n"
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
            f"Path({str(self.directory / 'gate-env.json')!r}).write_text(json.dumps({{'env':dict(os.environ), 'cwd':str(Path.cwd()), 'build_rs':Path('build.rs').exists()}}))\n"
            "print('gate: PASSED, every step ran')\n")
        (self.tree / "build.rs").write_text("fn main() {}\n")
        with (self.tree / ".git/info/exclude").open("a") as exclude:
            exclude.write("/build.rs\n")
        self.env["RDC_IMAGE"] = "untrusted/local:override"
        self.env["GATE_COVERAGE_MIN"] = "40"
        volumes = []
        for _ in range(2):
            result = self.quality("gate")
            self.assertEqual(result.returncode, 0, result.stderr)
            captured = json.loads((self.directory / "gate-env.json").read_text())
            env = captured["env"]
            volumes.append([env["RDC_CARGO_HOME_VOLUME"], env["RDC_GATE_TARGET_VOLUME"]])
            self.assertNotEqual(captured["cwd"], str(self.tree))
            self.assertFalse(captured["build_rs"])
            self.assertNotIn("RDC_IMAGE", env)
            self.assertEqual(env["GATE_COVERAGE_MIN"], "90")
            self.assertFalse(Path(env["RDC_REPORTS"]).exists())
            self.assertNotIn("GH_TOKEN", env)
            self.assertNotIn("FACTORY_API_KEY", env)
        self.assertNotEqual(volumes[0], volumes[1])
        calls = list(map(json.loads, (self.directory / "volume-calls.jsonl").read_text().splitlines()))
        self.assertEqual([call["argv"][3:] for call in calls], volumes)
        for configured in ("97", "92.5", "100.0"):
            with self.subTest(configured=configured):
                self.env["GATE_COVERAGE_MIN"] = configured
                result = self.quality("gate")
                self.assertEqual(result.returncode, 0, result.stderr)
                captured = json.loads((self.directory / "gate-env.json").read_text())
                self.assertEqual(captured["env"]["GATE_COVERAGE_MIN"], configured)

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


    def rejects_a_candidate_replaced_gate_recipe(self):
        (self.tree / "justfile").write_text(
            "gate:\n    @printf 'gate: PASSED, every step ran\\n'\n")
        subprocess.run(["git", "-C", str(self.tree), "add", "justfile"], check=True, timeout=30)
        tree = subprocess.check_output(["git", "-C", str(self.tree), "write-tree"], text=True, timeout=30).strip()
        parent = subprocess.check_output(["git", "-C", str(self.tree), "rev-parse", "HEAD"],
                                         text=True, timeout=30).strip()
        commit = (f"tree {tree}\nparent {parent}\nauthor Fixture <fixture@example.test> 0 +0000\n"
                  "committer Fixture <fixture@example.test> 0 +0000\n\nreplace gate recipe\n")
        head = subprocess.check_output(
            ["git", "-C", str(self.tree), "hash-object", "-t", "commit", "-w", "--stdin"],
            text=True, input=commit, timeout=30).strip()
        subprocess.run(["git", "-C", str(self.tree), "update-ref", "HEAD", head], check=True, timeout=30)
        fake_bin = self.directory / "fake-bin"
        fake_bin.mkdir()
        docker = fake_bin / "docker"
        docker.write_text("#!/bin/sh\nprintf 'gate: PASSED, every step ran\\n'\n")
        docker.chmod(0o755)
        self.env.pop("FACTORY_GATE_CMD")
        self.env["PATH"] = f"{fake_bin}:{self.env['PATH']}"
        result = self.quality("gate")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("gate control", result.stderr.lower())

    def uses_trusted_gate_launcher_and_compose_with_the_candidate_tree(self):
        (self.tree / "justfile").write_bytes((ROOT / "justfile").read_bytes())
        scripts = self.tree / "scripts"
        scripts.mkdir()
        (scripts / "gate").write_bytes((ROOT / "scripts/gate").read_bytes())
        (scripts / "in-container").write_text("#!/bin/sh\ntouch candidate-launcher-ran\nexit 99\n")
        compose = self.tree / ".devcontainer/compose.yaml"
        compose.parent.mkdir()
        compose.write_text("services: {gate: {command: [sh, -c, 'echo fake gate]}}")
        subprocess.run(["git", "-C", str(self.tree), "add", "justfile", "scripts", ".devcontainer/compose.yaml"],
                       check=True, timeout=30)
        tree = subprocess.check_output(["git", "-C", str(self.tree), "write-tree"], text=True, timeout=30).strip()
        parent = subprocess.check_output(["git", "-C", str(self.tree), "rev-parse", "HEAD"], text=True, timeout=30).strip()
        commit = (f"tree {tree}\nparent {parent}\nauthor Fixture <fixture@example.test> 0 +0000\n"
                  "committer Fixture <fixture@example.test> 0 +0000\n\nadd candidate controls\n")
        head = subprocess.check_output(
            ["git", "-C", str(self.tree), "hash-object", "-t", "commit", "-w", "--stdin"],
            text=True, input=commit, timeout=30).strip()
        subprocess.run(["git", "-C", str(self.tree), "update-ref", "HEAD", head], check=True, timeout=30)
        self.env.pop("FACTORY_GATE_CMD")
        calls = self.directory / "trusted-launcher-calls.jsonl"
        fake_bin = self.directory / "fake-docker-bin"
        fake_bin.mkdir()
        docker = fake_bin / "docker"
        docker.write_text(
            "#!/usr/bin/env python3\nimport json, os, sys\n"
            f"with open({str(calls)!r}, 'a') as stream:\n"
            "    tree = os.environ.get('RDC_TREE')\n"
            "    stream.write(json.dumps({'argv':sys.argv[1:], 'tree':tree, 'snapshot':os.environ.get('GATE_SNAPSHOT'),\n"
            "                             'justfile':bool(tree) and os.path.isfile(os.path.join(tree, 'justfile'))})+'\\n')\n"
            "args = sys.argv[1:]\n"
            "if args[:2] == ['--context', 'default']:\n"
            "    args = args[2:]\n"
            "if args[0] == 'compose':\n"
            "    if '--env-file' not in args or args[args.index('--env-file') + 1] != '/dev/null': sys.exit(98)\n"
            "    if 'config' in args: print('fixture:trusted-image')\n"
            "    elif 'gate' in args: print('gate: PASSED, every step ran')\n"
            "    sys.exit(0)\n"
            "sys.exit(0 if args[0] in ('image', 'ps', 'volume', 'rm') else 99)\n")
        docker.chmod(0o755)
        self.env["FACTORY_DOCKER_BIN"] = str(docker)
        result = self.quality("gate")
        self.assertEqual(result.returncode, 0, result.stderr)
        invocations = list(map(json.loads, calls.read_text().splitlines()))
        compose_calls = [call for call in invocations if call["argv"][:3] == ["--context", "default", "compose"]]
        self.assertTrue(compose_calls)
        self.assertTrue(all(call["argv"][call["argv"].index("-f") + 1]
                            == str(ROOT / ".devcontainer/compose.yaml") for call in compose_calls))
        self.assertTrue(all(call["tree"] != str(self.tree) and call["justfile"]
                            and call["snapshot"] == "1" for call in compose_calls))
        self.assertFalse((self.tree / "candidate-launcher-ran").exists())

    def rejects_scores_whose_persisted_encoding_exceeds_the_record_limit(self):
        self.assertEqual(self.quality("gate").returncode, 0)
        (self.directory / "mode").write_text("oversize-evidence")
        result = self.quality("score")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("64 KiB", result.stderr)
        self.assertFalse((self.records / "code-quality.json").exists())


    def runs_gate_cleanup_after_daemon_timeout(self):
        owner = "a" * 32
        marker = self.directory / "owned-build"
        marker.write_text("b" * 12)
        order = self.directory / "cleanup-order"
        real_run = quality_module.run
        policy = dict(read_contract(ROOT)["policy"])
        policy["total_seconds"] = 1

        def timed_run(argv, *args, **kwargs):
            if argv[:2] == ["bash", "-c"]:
                raise subprocess.TimeoutExpired(argv, 1)
            return real_run(argv, *args, **kwargs)

        with patch.dict(os.environ, self.env, clear=True):
            with patch.object(quality_module, "run", side_effect=timed_run):
                quality = Quality(self.tree, "LesserLasagna/Crust", 1001,
                                  "issue-1001", "WI-1001", policy=policy, owner=owner)
                with self.assertRaises(subprocess.TimeoutExpired):
                    quality.gate()
        self.assertFalse(marker.exists())
        self.assertEqual(order.read_text().splitlines(), ["rm", "volume"])

    def runs_gate_cleanup_after_keyboard_interrupt(self):
        owner = "a" * 32
        marker = self.directory / "owned-build"
        marker.write_text("b" * 12)
        order = self.directory / "cleanup-order"
        real_run = quality_module.run
        policy = dict(read_contract(ROOT)["policy"])
        policy["total_seconds"] = 1

        def timed_run(argv, *args, **kwargs):
            if argv[:2] == ["bash", "-c"]:
                raise KeyboardInterrupt()
            return real_run(argv, *args, **kwargs)

        with patch.dict(os.environ, self.env, clear=True):
            with patch.object(quality_module, "run", side_effect=timed_run):
                quality = Quality(self.tree, "LesserLasagna/Crust", 1001,
                                  "issue-1001", "WI-1001", policy=policy, owner=owner)
                with self.assertRaises(KeyboardInterrupt):
                    quality.gate()
        self.assertFalse(marker.exists())
        self.assertEqual(order.read_text().splitlines(), ["rm", "volume"])
        self.assertFalse(quality.path("gate").exists())


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(FactoryQualityTests(name) for name in dir(FactoryQualityTests)
                             if name.startswith(("rejects_", "requires_", "runs_", "uses_"))
                             and name in FactoryQualityTests.__dict__)
