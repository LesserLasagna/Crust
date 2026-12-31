"""Offline checks through the factory contract command."""

import json
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
COMMAND = ROOT / "scripts/factory-contract"


class FactoryContractTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.tree = Path(self.temp.name)
        shutil.copytree(ROOT / "factory", self.tree / "factory")
        shutil.copytree(ROOT / ".devcontainer", self.tree / ".devcontainer")
        shutil.copy(ROOT / ".kit-image-digest", self.tree)

    def contract(self):
        return subprocess.run(
            ["python3", str(COMMAND), str(self.tree)],
            capture_output=True, text=True, timeout=10,
        )

    def supported_manifest_reports_its_repository_and_stages(self):
        result = self.contract()
        self.assertEqual(result.returncode, 0, result.stderr)
        contract = json.loads(result.stdout)
        self.assertEqual(contract["repository"], "LesserLasagna/Crust")
        self.assertEqual(contract["stages"],
                         ["triage", "spec", "implement", "score", "handoff"])

    def rejects_broken_execution_contract(self):
        manifest = self.tree / "factory/factory.yaml"
        original = manifest.read_text()
        cases = {
            "duplicate": original + '\nname: duplicate\n',
            "alias": original.replace("worker: architect", "worker: *architect"),
            "flow": original.replace("worker: architect", "worker: [architect]"),
            "nested_duplicate": original.replace("worker: architect",
                                                 "worker: architect\n      worker: foreman", 1),
            "indentation": original.replace("    triage:", "     triage:", 1),
            "unknown": original + "\nunrecognized: value\n",
            "parallel_delivery": original.replace("maxInFlight: 1", "maxInFlight: 2"),
            "draft_default": original.replace("prDefaultState: ready", "prDefaultState: draft"),
            "missing_review": original.replace("independent_review:", "unrecognized_review:"),
            "unknown_review_field": original.replace(
                "independent_review:", "independent_review:\n          unknown: value"),
            "unsupported_block": original.replace("outputs: >-", "outputs: |"),
            "folded_indentation": original.replace(
                "        Ready implementation", "         Ready implementation"),
            "escape": original.replace("file: stages/triage.md", "file: ../AGENTS.md"),
            "worker": original.replace("worker: architect", "worker: missing"),
            "board": original.replace("triage: stage:triage", "triage: stage:done"),
            "version": original.replace('schemaVersion: "0.1"', 'schemaVersion: "0.2"'),
            "stage_sequence": original[:original.index("  stages:")] + "  stages:\n" + "".join(
                f"    - {stage}\n" for stage in ("triage", "spec", "implement", "score", "handoff"))
                + original[original.index("\nboard:") + 1:],
            "swapped_conditions": original.replace(
                "Either scorer returned revise or block (score < 0.8).", "SWAP").replace(
                "All scorers returned approve (score >= 0.8).",
                "Either scorer returned revise or block (score < 0.8).").replace(
                "SWAP", "All scorers returned approve (score >= 0.8)."),
        }
        for name, value in cases.items():
            with self.subTest(name=name):
                manifest.write_text(value)
                result = self.contract()
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("blocked", result.stderr)
        manifest.write_text(original)
        for path in ("factory/stages/triage.md",
                     "factory/scorers/code-quality/scorer.md"):
            target = self.tree / path
            contents = target.read_text()
            target.unlink()
            with self.subTest(missing=path):
                self.assertNotEqual(self.contract().returncode, 0)
            target.write_text(contents)
        runner = self.tree / "factory/runners/rust-devcontainer.yaml"
        runner.write_text(re.sub(r"sha256:[0-9a-f]{64}", "sha256:" + "a" * 64, runner.read_text()))
        self.assertNotEqual(self.contract().returncode, 0)

    def rejects_an_active_compose_image_pinned_only_in_a_comment(self):
        compose = self.tree / ".devcontainer/compose.yaml"
        original = compose.read_text()
        active = next(line for line in original.splitlines() if line.lstrip().startswith("image:"))
        mutated = re.sub(r"sha256:[0-9a-f]{64}", "sha256:" + "a" * 64, active)
        compose.write_text(original.replace(active, "  # " + active.strip() + "\n" + mutated))
        result = self.contract()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("compose image", result.stderr)

    def rejects_arbitrary_compose_image_alongside_pinned_e2e_sidecar(self):
        compose = self.tree / ".devcontainer/compose.yaml"
        original = compose.read_text()
        self.assertEqual(self.contract().returncode, 0)
        compose.write_text(original + "\n  rogue:\n    image: ubuntu:latest\n")
        result = self.contract()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("compose image", result.stderr)
        gate_override = original.replace(
            "  gate:\n    <<: [*image, *hardening, *offline-cargo-entrypoint]\n",
            "  gate:\n    <<: [*image, *hardening, *offline-cargo-entrypoint]\n"
            "    image: ${E2E_IMAGE:-mcr.microsoft.com/playwright:v1.52.0-noble}\n",
        )
        self.assertNotEqual(gate_override, original)
        compose.write_text(gate_override)
        result = self.contract()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("compose image", result.stderr)

    def supported_folded_outputs_are_plain_text(self):
        result = subprocess.run(
            [sys.executable, "-B", "-c",
             "import json, sys; from pathlib import Path; "
             "from factorylib.contract import literal_manifest; "
             "print(json.dumps(literal_manifest(Path(sys.argv[1]))))",
             str(self.tree / "factory/factory.yaml")],
            cwd=ROOT / "scripts", capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        manifest = json.loads(result.stdout)
        handoff = manifest["blueprint"]["stages"]["handoff"]
        self.assertEqual(
            handoff["outputs"],
            "Ready implementation and metadata PRs merged by protected atomic delivery, "
            "resolved independent review, current-head CI and full-gate evidence, "
            "archived specs, verified done metadata on main, issue closure, and "
            "passing audit-labels and audit-project.")
        self.assertIn("Standards and Spec axes", handoff["gates"]["independent_review"]["prompt"])

    def rejects_escaped_symlinks_and_invalid_runtime_policy(self):
        target = self.tree / "factory/stages/triage.md"
        target.unlink()
        outside = self.tree / "outside.md"
        outside.write_text("outside")
        target.symlink_to(outside)
        self.assertNotEqual(self.contract().returncode, 0)
        target.unlink()
        target.write_text("restored prompt")
        policy = self.tree / "factory/runtime-policy.json"
        original = policy.read_text()
        cases = [
            original.replace('"version": 1', '"version": 2'),
            original.replace('"protected-two-pr-atomic"', '"protected-two-pr-squash"'),
            original.replace('"revision_attempts": 3', '"revision_attempts": true'),
            original.replace('"revision_attempts": 3', '"revision_attempts": 4'),
            original.replace('"total_seconds": 3480', '"total_seconds": 3601'),
            original.replace('"worker_seconds": 600', '"worker_seconds": 601'),
            original.replace('"version": 1', '"version": 1, "version": 1'),
            original[:-2] + ', "unknown": 1}\n',
        ]
        for value in cases:
            with self.subTest(policy=value):
                policy.write_text(value)
                self.assertNotEqual(self.contract().returncode, 0)


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(
        FactoryContractTests(name) for name in dir(FactoryContractTests)
        if name.startswith(("supported_", "rejects_"))
    )


if __name__ == "__main__":
    unittest.main()
