"""Workflow admission and token policy checks on the checked-in workflows."""

from pathlib import Path
import re
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github/workflows"


def job(text, name):
    match = re.search(rf"^  {name}:\n(.*?)(?=^  [a-z][a-z-]*:\n|\Z)", text, re.M | re.S)
    if not match:
        raise AssertionError(f"missing job {name}")
    return match[1]


class FeaturePipelineWorkflowTests(unittest.TestCase):
    def setUp(self):
        self.text = (WORKFLOWS / "feature-pipeline.yml").read_text()

    def authorizes_before_any_board_mutation(self):
        intake = job(self.text, "board-intake")
        self.assertIn("issues: read", intake)
        self.assertNotIn("issues: write", intake)
        for mutation in ("sync-labels", "feature-pipeline start", "issue edit", "issue comment"):
            self.assertNotIn(mutation, intake)
        self.assertLess(intake.index("feature-pipeline authorize"), intake.index("authorized=true"))
        self.assertIn('$\'open\\tfalse\'', intake)
        # Only a verified denial skips; an unknown authority fails the job.
        self.assertIn('if [ "$authorization_status" -gt 1 ]; then', intake)
        self.assertNotIn('if ! scripts/feature-pipeline authorize', intake)
        droid = job(self.text, "droid-pipeline")
        self.assertIn("needs.board-intake.outputs.authorized == 'true'", droid)
        credentials = droid.index("Check delivery credentials")
        self.assertIn("gh project view 4", droid[credentials:droid.index("Checkout repository")])
        self.assertLess(credentials, droid.index("sync-labels"))
        self.assertLess(droid.index("factory-readiness --online --json"), droid.index("sync-labels"))
        block = droid.index("Block autonomy until worker inference is brokered")
        self.assertLess(block, credentials)
        self.assertIn("exit 1", droid[block:credentials])
        self.assertLess(droid.index("sync-labels"), droid.index("scripts/run-droid-pipeline"))
        # The controller performs admission itself, so it can recover partial transitions.
        self.assertNotIn("feature-pipeline start", droid)

    def serializes_each_issue_across_event_types(self):
        self.assertIsNone(re.search(r"^concurrency:", self.text, re.M))
        droid = job(self.text, "droid-pipeline")
        group = re.search(r"^      group: (.*)$", droid, re.M)[1]
        self.assertIn("github.repository", group)
        self.assertIn("needs.board-intake.outputs.issue", group)
        self.assertNotIn("inputs.issue_number", group)
        self.assertIn("cancel-in-progress: false", droid)

    def rejects_workflow_suppressing_token_fallback(self):
        droid = job(self.text, "droid-pipeline")
        self.assertNotIn("falling back to GITHUB_TOKEN", droid)
        self.assertNotIn("|| secrets.GITHUB_TOKEN", droid)
        self.assertNotRegex(droid, r"GH_TOKEN: \$\{\{ secrets.GITHUB_TOKEN \}\}")

    def rejects_review_without_synchronize_permissions_or_container_preflight(self):
        review = (WORKFLOWS / "droid-review.yml").read_text()
        self.assertRegex(review, r"types: \[[^]]*synchronize[^]]*\]")
        self.assertRegex(review, r"types: \[[^]]*edited[^]]*\]")
        body = job(review, "droid-review")
        self.assertIn("checks: write", body)
        self.assertIn("packages: read", body)
        self.assertNotIn("contents: write", body)
        self.assertLess(body.index("docker login ghcr.io"), body.index("scripts/in-container just preflight"))
        self.assertLess(body.index("scripts/in-container just preflight"), body.index("repository: Factory-AI/droid-action"))
        self.assertNotIn("continue-on-error", body)
        self.assertIn("automatic_security_review: true", body)
        self.assertIn("uses: ./.reports/droid-action", body)
        self.assertIn("ref: 035954f0d86a72304d87a75a8625aa34699e1274", body)
        self.assertIn('options.context.eventAction === "edited"', body)
        self.assertIn('context.eventAction === "edited"', body)
        triggers = re.search(r"review_auto_triggers: (.*)", body)
        self.assertIsNotNone(triggers)
        self.assertEqual(set(triggers[1].split(",")),
                         {"opened", "edited", "reopened", "synchronize", "ready_for_review"})
        self.assertIn("ref: ${{ github.event.pull_request.base.sha }}", body)
        self.assertIn("run: .reports/review-base/scripts/in-container just preflight", body)

    def requires_non_mutating_readiness_and_sanitized_reports(self):
        body = job(self.text, "droid-pipeline")
        self.assertLess(body.index("scripts/in-container just preflight"),
                        body.index("factory-readiness --online --json"))
        self.assertLess(body.index("factory-readiness --online --json"), body.index("scripts/run-droid-pipeline"))
        # Identity comes only from maintainer variables and never replaces an existing one.
        for line in body.splitlines():
            if "git config --global user." in line and "--get" not in line:
                self.assertRegex(line, r"if ! git config --global --get user\.(name|email) >/dev/null; then")
                self.assertRegex(line, r'"\$GIT_(NAME|EMAIL)"')
        self.assertIn("vars.FACTORY_GIT_NAME", body)
        self.assertIn("git -c user.useConfigOnly=true var GIT_AUTHOR_IDENT", body)
        self.assertGreaterEqual(int(re.search(r"timeout-minutes: (\d+)", body)[1]), 75)
        self.assertIn("path: .reports/factory/*.json", body)
        self.assertNotIn("path: .reports/\n", body)

    def isolates_retarget_patch_python_from_pr_working_directory(self):
        review = (WORKFLOWS / "droid-review.yml").read_text()
        match = re.search(
            r"- name: Bind retargeted reviews to fresh code and security results\n"
            r"\s+if: [^\n]+\n"
            r"\s+run: \|\n((?:          .*\n)+)",
            review,
        )
        self.assertIsNotNone(match)
        script = "\n".join(line[10:] for line in match[1].splitlines()) + "\n"
        self.assertIn("python3 -I ", script)
        with tempfile.TemporaryDirectory(prefix="crust-workflow-python-") as tmp:
            root = Path(tmp)
            marker = root / "poisoned"
            (root / "pathlib.py").write_text(
                f"open({str(marker)!r}, 'w').write('ran')\nraise RuntimeError('poison pathlib')\n"
            )
            lifecycle = root / ".reports/droid-action/src/github/operations/review-lifecycle.ts"
            lifecycle.parent.mkdir(parents=True)
            lifecycle.write_text(
                "function review() {\n"
                "  const plan = planIncrementalReview({\n"
                "    full: options.full,\n"
                "  });\n"
                "  run({ full: options.full, });\n"
                "}\n"
            )
            tag = root / ".reports/droid-action/src/tag/index.ts"
            tag.parent.mkdir(parents=True)
            tag.write_text(
                "async function shouldSkip(context: any): Promise<boolean> {\n"
                "  const { owner, repo } = context.repository;\n"
                "  return Boolean(owner && repo);\n"
                "}\n"
            )
            result = subprocess.run(
                ["/bin/sh", "-eu", "-c", script],
                cwd=root,
                capture_output=True,
                text=True,
                timeout=15,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse(marker.exists(), "PR-controlled pathlib.py executed during workflow patch")
            self.assertIn('options.context.eventAction === "edited"', lifecycle.read_text())
            self.assertIn('if (context.eventAction === "edited") return false;', tag.read_text())


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(
        FeaturePipelineWorkflowTests(name) for name in dir(FeaturePipelineWorkflowTests)
        if name.startswith(("authorizes_", "serializes_", "rejects_", "requires_", "isolates_"))
    )


if __name__ == "__main__":
    unittest.main()
