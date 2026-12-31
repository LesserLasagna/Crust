"""Workflow admission and token policy checks on the checked-in workflows."""

import hashlib
from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader
import json
import os
from pathlib import Path
import re
import shlex
import stat
import subprocess
import sys
import tempfile
import unittest
import zipfile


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
        self.assertNotIn("Block autonomy until worker inference is brokered", droid)
        self.assertLess(droid.index("sync-labels"), droid.index("scripts/run-droid-pipeline"))
        # The controller performs admission itself, so it can recover partial transitions.
        self.assertNotIn("feature-pipeline start", droid)

    def serializes_each_issue_across_event_types(self):
        self.assertIsNone(re.search(r"^concurrency:", self.text, re.M))
        droid = job(self.text, "droid-pipeline")
        group = re.search(r"^      group: (.*)$", droid, re.M)[1]
        self.assertEqual(group, "feature-pipeline-delivery-${{ github.repository }}")
        self.assertNotIn("inputs.issue_number", group)
        self.assertNotIn("needs.board-intake.outputs.issue", group)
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
        # Only Setup Bun and the Droid step may continue-on-error so a Bun setup or
        # Droid failure reaches the Claude fallback while the job still fails closed
        # when neither review completes successfully.
        self.assertEqual(body.count("continue-on-error"), 2)
        self.assertRegex(
            body,
            r"- name: Setup Bun\n\s+id: bun\n\s+if: steps\.key\.outputs\.present == 'true'\n\s+continue-on-error: true",
        )
        self.assertRegex(
            body,
            r"- name: Run Droid Auto Review\n\s+id: droid\n\s+if: steps\.key\.outputs\.present == 'true' && steps\.bun\.outcome == 'success'\n\s+continue-on-error: true",
        )
        self.assertIn(
            "if: (steps.key.outputs.present != 'true' || steps.bun.outcome != 'success' || steps.droid.outcome == 'failure') && steps.anthropic_key.outputs.present == 'true'",
            body,
        )
        self.assertIn(
            'if: "!cancelled() && steps.key.outputs.present == \'true\' && steps.droid.outcome != \'success\' && steps.claude.outcome != \'success\'"',
            body,
        )
        self.assertIn("exit 1", body[body.index("Fail when Droid review failed without Claude fallback"):])
        self.assertIn("automatic_security_review: true", body)
        self.assertIn("uses: ./.reports/droid-action", body)
        self.assertRegex(body, r"(?m)repository:\s+Factory-AI/droid-action\n\s+ref:\s+[0-9a-f]{40}(?:\s+#.*)?$")
        # Prefer the trusted base checkout; bootstrap only with an exact SHA-256 digest pin.
        self.assertIn("python3 -I .reports/review-base/scripts/patch-droid-retarget .reports/droid-action", body)
        self.assertIn("python3 -I scripts/patch-droid-retarget .reports/droid-action", body)
        self.assertNotIn("python3 - <<", body)
        patch_bytes = (ROOT / "scripts/patch-droid-retarget").read_bytes()
        patch_digest = hashlib.sha256(patch_bytes).hexdigest()
        self.assertIn(f'expected="{patch_digest}"', body)
        patch_script = patch_bytes.decode("utf-8")
        self.assertIn('options.context.eventAction === "edited"', patch_script)
        self.assertIn('context.eventAction === "edited"', patch_script)
        triggers = re.search(r"review_auto_triggers: (.*)", body)
        self.assertIsNotNone(triggers)
        self.assertEqual(set(triggers[1].split(",")),
                         {"opened", "edited", "reopened", "synchronize", "ready_for_review"})
        self.assertIn("ref: ${{ github.event.pull_request.base.sha }}", body)
        self.assertIn("run: .reports/review-base/scripts/in-container just preflight", body)
        # The credentialed review job must never restore PR-writable setup-bun caches;
        # it fetches the pinned Bun release archive directly and verifies SHA-256 before extraction.
        self.assertNotIn("oven-sh/setup-bun", body)
        self.assertIn("https://github.com/oven-sh/bun/releases/download/bun-v1.4.5/${asset}.zip", body)
        self.assertLess(body.index('sha256sum "${tmp}/${asset}.zip"'), body.index('unzip -q -o "${tmp}/${asset}.zip"'))
        self.assertIn("path_to_bun_executable: ${{ steps.bun.outputs.bun-path }}", body)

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

    def requires_ci_verification_of_shared_droid_retarget_patch(self):
        pr_trigger = re.search(r"^  pull_request:\n((?:    .*\n)+)", self.text, re.M)
        self.assertIsNotNone(pr_trigger)
        pr_types = re.search(r"types:\s*\[([^\]]+)\]", pr_trigger[1])
        self.assertIsNotNone(pr_types)
        self.assertEqual(
            {t.strip() for t in pr_types[1].split(",")},
            {"opened", "synchronize", "reopened", "edited", "ready_for_review"},
        )

        verify = job(self.text, "verify-droid-retarget")
        self.assertIn("contents: read", verify)
        self.assertNotIn("secrets.", verify)
        self.assertIn("repository: Factory-AI/droid-action", verify)
        self.assertNotRegex(verify, r"repository:\s+Factory-AI/droid-action\n\s+ref:\s+\$\{\{")
        self.assertIn("ref: ${{ github.event.pull_request.base.sha }}", verify)
        self.assertIn(".reports/review-base/scripts/patch-droid-retarget .reports/droid-action-base", verify)
        self.assertIn("scripts/patch-droid-retarget --print-pin", verify)
        self.assertEqual(verify.count("persist-credentials: false"), 3)
        self.assertRegex(verify, r"(?m)^\s*run: scripts/patch-droid-retarget \.reports/droid-action$")
        self.assertRegex(verify, r"(?m)^\s*run: node scripts/tests/check_droid_retarget\.mjs \.reports/droid-action$")
        self.assertRegex(verify, r"(?m)^\s*uses: oven-sh/setup-bun@[0-9a-fA-F]{40}(?:\s+#.*)?$")
        self.assertRegex(
            verify,
            r"(?m)^\s*run: python3 scripts/tests/adapt_droid_upstream_tests\.py \.reports/droid-action$",
        )
        self.assertIn("bun install --frozen-lockfile", verify)
        self.assertIn("bun test", verify)

        script = str(ROOT / "scripts/patch-droid-retarget")
        pin = subprocess.run([script, "--print-pin"], capture_output=True, text=True, timeout=15)
        self.assertEqual(pin.returncode, 0, pin.stderr)
        pinned_sha = pin.stdout.strip()
        self.assertRegex(pinned_sha, r"^[0-9a-f]{40}$")
        review = (WORKFLOWS / "droid-review.yml").read_text()
        self.assertRegex(review, rf"(?m)^\s*ref:\s+{re.escape(pinned_sha)}(?:\s+#.*)?$")
        self.assertRegex(verify, rf"(?m)^\s*ref:\s+{re.escape(pinned_sha)}(?:\s+#.*)?$")

        loader = SourceFileLoader("patch_droid_retarget", script)
        spec = spec_from_loader(loader.name, loader)
        patch_mod = module_from_spec(spec)
        loader.exec_module(patch_mod)

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            # Flow-style checkout mapping is supported and extracts the full 40-char SHA.
            flow_wf = root / "flow.yml"
            flow_sha = "a" * 40
            flow_wf.write_text(
                "jobs:\n  droid-review:\n    steps:\n"
                "      - uses: actions/checkout@abc\n"
                f"        with: {{repository: Factory-AI/droid-action, ref: {flow_sha}, path: .reports/droid-action}}\n"
            )
            self.assertEqual(patch_mod.extract_pinned_ref(flow_wf), flow_sha)

            # Multiline block scalar on the step's opening dash key does not swallow sibling keys,
            # and uppercase/mixed-case 40-char hex SHAs normalize to lowercase.
            multiline_wf = root / "multiline.yml"
            mixed_sha = "AbCdEf0123456789" * 2 + "DeAdBeEf"
            multiline_wf.write_text(
                "jobs:\n  droid-review:\n    steps:\n"
                "      - name: >-\n"
                "          Checkout pinned review action\n"
                "          across multiple lines\n"
                "        uses: actions/checkout@abc\n"
                "        with:\n"
                "          repository: Factory-AI/droid-action\n"
                f"          ref: {mixed_sha}\n"
                "          path: .reports/droid-action\n"
            )
            self.assertEqual(patch_mod.extract_pinned_ref(multiline_wf), mixed_sha.lower())

            # Checkout-shaped text inside a run block scalar, a strategy.matrix.steps axis,
            # or outside direct jobs.droid-review.steps is ignored.
            heredoc_wf = root / "heredoc.yml"
            heredoc_sha = "b" * 40
            decoy_sha = "c" * 40
            heredoc_wf.write_text(
                "jobs:\n"
                "  droid-review:\n"
                "    strategy:\n"
                "      matrix:\n"
                "        steps:\n"
                "          - uses: actions/checkout@abc\n"
                "            with:\n"
                "              repository: Factory-AI/droid-action\n"
                f"              ref: {decoy_sha}\n"
                "              path: .reports/droid-action\n"
                "    steps:\n"
                "      - name: Print example yaml\n"
                "        run: |\n"
                "          cat <<'YAML'\n"
                "          - uses: actions/checkout@abc\n"
                "            with:\n"
                "              repository: Factory-AI/droid-action\n"
                f"              ref: {decoy_sha}\n"
                "              path: .reports/droid-action\n"
                "          YAML\n"
                "      - uses: actions/checkout@abc\n"
                "        with:\n"
                "          repository: Factory-AI/droid-action\n"
                f"          ref: {heredoc_sha}\n"
                "          path: .reports/droid-action\n"
            )
            self.assertEqual(patch_mod.extract_pinned_ref(heredoc_wf), heredoc_sha)

            # Invalid or missing pin fails closed.
            bad_wf = root / "bad.yml"
            bad_wf.write_text("jobs:\n  droid-review:\n    steps:\n      - uses: actions/checkout@abc\n        with:\n          repository: Factory-AI/droid-action\n          ref: v14\n          path: .reports/droid-action\n")
            with self.assertRaises(ValueError):
                patch_mod.extract_pinned_ref(bad_wf)

            # Applying the patch transforms all target files atomically and fails closed on anchor drift.
            markers = root / "src/core/review/markers/index.ts"
            types_file = root / "src/core/review/validated/types.ts"
            retention = root / "src/core/review/state-retention.ts"
            lc = root / "src/github/operations/review-lifecycle.ts"
            post_review = root / "src/entrypoints/github-post-review.ts"
            tag = root / "src/tag/index.ts"
            action = root / "action.yml"
            markers.parent.mkdir(parents=True)
            types_file.parent.mkdir(parents=True)
            retention.parent.mkdir(parents=True, exist_ok=True)
            lc.parent.mkdir(parents=True)
            post_review.parent.mkdir(parents=True)
            tag.parent.mkdir(parents=True)
            markers_orig = (
                "export type ReviewState = {\n"
                "  head: string;\n"
                "  securityReviewedHead?: string;\n"
                "};\n"
                "export function decodeReviewState(value: any, data: any = {}) {\n"
                "  return {\n"
                '    ...(typeof value.securityReviewedHead === "string" &&\n'
                "    /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/i.test(value.securityReviewedHead)\n"
                "      ? { securityReviewedHead: value.securityReviewedHead }\n"
                "      : {}),\n"
                '    ...(data.pendingThreadAction === "resolve" ||\n'
                '    data.pendingThreadAction === "reopen"\n'
                "      ? { pendingThreadAction: data.pendingThreadAction }\n"
                "      : {}),\n"
                "        ...(finding.fixedIn ? { fixedIn: finding.fixedIn } : {}),\n"
                "  };\n"
                "}\n"
            )
            types_orig = (
                "export type ValidatedFinding = {\n"
                '  pendingThreadAction?: "resolve" | "reopen";\n'
                "};\n"
            )
            retention_orig = (
                "export function compact(finding: any) {\n"
                "  return {\n"
                "    ...(finding.pendingThreadAction\n"
                "      ? { pendingThreadAction: finding.pendingThreadAction }\n"
                "      : {}),\n"
                "  };\n"
                "}\n"
            )
            lc_orig = (
                "export async function prepareReviewLifecycle(options) {\n"
                "  const plan = planIncrementalReview({\n"
                "    full: options.full,\n"
                "  });\n"
                "  return { full: options.full, plan };\n"
                "}\n"
                "export async function finishReviewLifecycle(run, failed) {\n"
                "  if (\n"
                "    !failed &&\n"
                "    !run.superseded &&\n"
                "    run.securityOnly\n"
                "  )\n"
                "    run.state.securityReviewedHead = run.head;\n"
                "}\n"
                "  /** Whether Droid, not a person, resolved the thread. */\n"
                "  resolvedByDroid?: boolean;\n"
                "};\n"
                "      const comments = node.comments.nodes.map(toComment);\n"
                "      let commentPage = node.comments.pageInfo;\n"
                "      const seenCursors = new Set<string>();\n"
                "      while (commentPage?.hasNextPage) {\n"
                "        const after = commentPage.endCursor;\n"
                "        if (!after || seenCursors.has(after))\n"
                "          throw new Error(\n"
                '            "GitHub did not provide a new review-comment page cursor.",\n'
                "          );\n"
                "        seenCursors.add(after);\n"
                "        const next = await options.octokit.graphql<{\n"
                "          node: {\n"
                "            comments: {\n"
                "              nodes: Array<\n"
                "                Pick<\n"
                '                  ThreadNode["comments"]["nodes"][number],\n'
                '                  "databaseId" | "body" | "author"\n'
                "                >\n"
                "              >;\n"
                "              pageInfo: { hasNextPage: boolean; endCursor: string | null };\n"
                "            };\n"
                "          };\n"
                "        }>(\n"
                "          `query DroidReviewThreadComments($id:ID!,$cursor:String!) {\n"
                "            node(id:$id) { ... on PullRequestReviewThread { comments(first:100,after:$cursor) {\n"
                "              nodes { databaseId body author { __typename login ... on User { databaseId } ... on Bot { databaseId } } } pageInfo { hasNextPage endCursor }\n"
                "            } } }\n"
                "          }`,\n"
                "          { id: node.id, cursor: after },\n"
                "        );\n"
                "        comments.push(...next.node.comments.nodes.map(toComment));\n"
                "        commentPage = next.node.comments.pageInfo;\n"
                "      }\n"
                "        resolvedByDroid: node.isResolved && byDroid(node.resolvedBy),\n"
                "        url: root.url,\n"
                "        findingId: marker.id,\n"
                "        comments,\n"
                "      });\n"
                "export async function resolveDroidThread(options: {\n"
                "  octokit: Octokits;\n"
                "  owner: string;\n"
                "  repo: string;\n"
                "  prNumber: number;\n"
                "  thread: DroidReviewThread;\n"
                "  head?: string;\n"
                "  reply?: boolean;\n"
                "}): Promise<void> {\n"
                "  if (options.thread.resolved) return;\n"
                "  const reply =\n"
                "    options.reply !== false && options.head\n"
                "      ? fixedReplyBody(options.head)\n"
                "      : undefined;\n"
                "  if (\n"
                "    reply &&\n"
                "    !options.thread.comments.some((comment) => comment.body === reply)\n"
                "  ) {\n"
                "    const response =\n"
                "      await options.octokit.rest.pulls.createReplyForReviewComment({\n"
                "        owner: options.owner,\n"
                "        repo: options.repo,\n"
                "        pull_number: options.prNumber,\n"
                "        comment_id: options.thread.commentId,\n"
                "        body: reply,\n"
                "      });\n"
                "    options.thread.comments.push({\n"
                "      id: response.data.id,\n"
                "      body: reply,\n"
                "      byDroid: true,\n"
                "    });\n"
                "  }\n"
                "}\n"
            )
            tag_orig = (
                "export async function hasExistingSecurityReview(octokit, context): Promise<boolean> {\n"
                "  const { owner, repo } = context.repository;\n"
                "    const comments = await octokit.rest.issues.listComments({\n"
                "      owner, repo,\n"
                "    });\n"
                "  return (\n"
                "        Boolean(owner && repo && comments) &&\n"
                "        state.securityReviewedHead === pr.headRefOid\n"
                "      );\n"
                "}\n"
            )
            action_orig = (
                '          REVIEW_SECURITY_ONLY="${REVIEW_SECURITY_ONLY:-}" \\\n' * 8
                + "        REVIEW_SECURITY_ONLY: ${{ steps.prepare.outputs.review_security_only }}\n" * 8
            )
            post_review_orig = (
                'import { lastFixedIn } from "../core/review/state-retention";\n'
                "async function post() {\n"
                "        let reply =\n"
                "          previous.find((prior) => prior.id === finding.id)?.state !==\n"
                '          "resolved";\n'
                "        if (thread && !thread.resolved)\n"
                "          await optionalGitHubOperation(() => {\n"
                "            const sendReply = reply;\n"
                "            reply = false;\n"
                "            return resolveDroidThread({\n"
                "              octokit,\n"
                "              owner: lifecycle.owner,\n"
                "              repo: lifecycle.repo,\n"
                "              prNumber: lifecycle.prNumber,\n"
                "              thread,\n"
                "              head: finding.fixedIn,\n"
                "              reply: sendReply,\n"
                "            });\n"
                "          }, lifecycleWarning(lifecycle));\n"
                "        if (thread?.resolved) finding.pendingThreadAction = undefined;\n"
                "}\n"
            )
            markers.write_text(markers_orig)
            types_file.write_text(types_orig)
            retention.write_text(retention_orig)
            lc.write_text(lc_orig)
            post_review.write_text(post_review_orig)
            tag.write_text(tag_orig)
            action.write_text(action_orig)
            ok = subprocess.run([script, str(root)], capture_output=True, text=True, timeout=15)
            self.assertEqual(ok.returncode, 0, ok.stderr)
            self.assertIn("securityReviewedBase?: string;", markers.read_text())
            self.assertIn("? { securityReviewedBase: value.securityReviewedBase }", markers.read_text())
            self.assertIn('finding.fixedReplyState === "confirmed"', markers.read_text())
            self.assertIn("hasPendingThreadWork", lc.read_text())
            self.assertIn("fixedReplyState?: \"needed\" | \"ambiguous\" | \"confirmed\";", types_file.read_text())
            self.assertIn("fixedReplyState: finding.fixedReplyState", retention.read_text())
            self.assertIn("state.base && targetBase && state.base !== targetBase", lc.read_text())
            self.assertIn("delete state.securityReviewedHead;", lc.read_text())
            self.assertIn("delete state.securityReviewedBase;", lc.read_text())
            self.assertIn("state.securityReviewedBase !== targetBase", lc.read_text())
            self.assertIn("run.state.securityReviewedBase = run.base;", lc.read_text())
            self.assertIn("options.thread.comments.some((comment) => !comment.byDroid)", lc.read_text())
            self.assertIn("loadDroidThreadById", lc.read_text())
            self.assertIn("appendRemainingThreadComments", lc.read_text())
            self.assertEqual(lc.read_text().count("query DroidReviewThreadComments("), 1)
            self.assertIn("trustedViewer?: string;", lc.read_text())
            self.assertIn("autoResolveEnabled", lc.read_text())
            self.assertIn("not confirmed on GitHub", lc.read_text())
            self.assertIn("onReplyConfirmed", post_review.read_text())
            self.assertIn("onReplyAmbiguous", post_review.read_text())
            self.assertIn("onSkipAutoResolve", lc.read_text())
            self.assertIn("onSkipAutoResolve", post_review.read_text())
            self.assertNotIn("full: options.full,", lc.read_text())
            self.assertIn('if (context.eventAction === "edited") return false;', tag.read_text())
            self.assertIn("await octokit.rest.pulls.get(", tag.read_text())
            self.assertNotIn("typeof octokit.rest?.pulls?.get", tag.read_text())
            self.assertIn("state.securityReviewedBase === targetBase", tag.read_text())
            self.assertEqual(
                action.read_text().count('SECURITY_REVIEW_ENABLED="${SECURITY_REVIEW_ENABLED:-}" \\'),
                8,
            )
            self.assertEqual(
                action.read_text().count("SECURITY_REVIEW_ENABLED: ${{ steps.prepare.outputs.run_security_review }}"),
                8,
            )

            # Re-applying against already-patched files fails closed.
            again = subprocess.run([script, str(root)], capture_output=True, text=True, timeout=15)
            self.assertEqual(again.returncode, 1)

            # Drift in a later file leaves earlier files untouched.
            markers.write_text(markers_orig)
            types_file.write_text(types_orig)
            retention.write_text(retention_orig)
            lc.write_text(lc_orig)
            post_review.write_text(post_review_orig)
            tag.write_text(tag_orig)
            action.write_text("runs:\n  steps: []\n")
            drift = subprocess.run([script, str(root)], capture_output=True, text=True, timeout=15)
            self.assertEqual(drift.returncode, 1)
            self.assertEqual(markers.read_text(), markers_orig)
            self.assertEqual(types_file.read_text(), types_orig)
            self.assertEqual(retention.read_text(), retention_orig)
            self.assertEqual(lc.read_text(), lc_orig)
            self.assertEqual(post_review.read_text(), post_review_orig)
            self.assertEqual(tag.read_text(), tag_orig)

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
            base_helper = root / ".reports/review-base/scripts/patch-droid-retarget"
            base_helper.parent.mkdir(parents=True)
            base_helper.write_bytes((ROOT / "scripts/patch-droid-retarget").read_bytes())
            base_helper.chmod(0o755)
            markers = root / ".reports/droid-action/src/core/review/markers/index.ts"
            markers.parent.mkdir(parents=True)
            markers.write_text(
                "export type ReviewState = {\n"
                "  securityReviewedHead?: string;\n"
                "};\n"
                '    ...(typeof value.securityReviewedHead === "string" &&\n'
                "    /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/i.test(value.securityReviewedHead)\n"
                "      ? { securityReviewedHead: value.securityReviewedHead }\n"
                "      : {}),\n"
                '    ...(data.pendingThreadAction === "resolve" ||\n'
                '    data.pendingThreadAction === "reopen"\n'
                "      ? { pendingThreadAction: data.pendingThreadAction }\n"
                "      : {}),\n"
                "        ...(finding.fixedIn ? { fixedIn: finding.fixedIn } : {}),\n"
            )
            types_file = root / ".reports/droid-action/src/core/review/validated/types.ts"
            types_file.parent.mkdir(parents=True)
            types_file.write_text(
                "export type F = {\n"
                '  pendingThreadAction?: "resolve" | "reopen";\n'
                "};\n"
            )
            retention = root / ".reports/droid-action/src/core/review/state-retention.ts"
            retention.write_text(
                "export const c = (finding: any) => ({\n"
                "    ...(finding.pendingThreadAction\n"
                "      ? { pendingThreadAction: finding.pendingThreadAction }\n"
                "      : {}),\n"
                "});\n"
            )
            lifecycle = root / ".reports/droid-action/src/github/operations/review-lifecycle.ts"
            lifecycle.parent.mkdir(parents=True)
            lifecycle.write_text(
                "function review() {\n"
                "  const plan = planIncrementalReview({\n"
                "    full: options.full,\n"
                "  });\n"
                "  run({ full: options.full, });\n"
                "  if (\n"
                "    !failed &&\n"
                "    !run.superseded &&\n"
                "    run.securityOnly\n"
                "  )\n"
                "    run.state.securityReviewedHead = run.head;\n"
                "}\n"
                "  /** Whether Droid, not a person, resolved the thread. */\n"
                "  resolvedByDroid?: boolean;\n"
                "};\n"
                "      const comments = node.comments.nodes.map(toComment);\n"
                "      let commentPage = node.comments.pageInfo;\n"
                "      const seenCursors = new Set<string>();\n"
                "      while (commentPage?.hasNextPage) {\n"
                "        const after = commentPage.endCursor;\n"
                "        if (!after || seenCursors.has(after))\n"
                "          throw new Error(\n"
                '            "GitHub did not provide a new review-comment page cursor.",\n'
                "          );\n"
                "        seenCursors.add(after);\n"
                "        const next = await options.octokit.graphql<{\n"
                "          node: {\n"
                "            comments: {\n"
                "              nodes: Array<\n"
                "                Pick<\n"
                '                  ThreadNode["comments"]["nodes"][number],\n'
                '                  "databaseId" | "body" | "author"\n'
                "                >\n"
                "              >;\n"
                "              pageInfo: { hasNextPage: boolean; endCursor: string | null };\n"
                "            };\n"
                "          };\n"
                "        }>(\n"
                "          `query DroidReviewThreadComments($id:ID!,$cursor:String!) {\n"
                "            node(id:$id) { ... on PullRequestReviewThread { comments(first:100,after:$cursor) {\n"
                "              nodes { databaseId body author { __typename login ... on User { databaseId } ... on Bot { databaseId } } } pageInfo { hasNextPage endCursor }\n"
                "            } } }\n"
                "          }`,\n"
                "          { id: node.id, cursor: after },\n"
                "        );\n"
                "        comments.push(...next.node.comments.nodes.map(toComment));\n"
                "        commentPage = next.node.comments.pageInfo;\n"
                "      }\n"
                "        resolvedByDroid: node.isResolved && byDroid(node.resolvedBy),\n"
                "        url: root.url,\n"
                "        findingId: marker.id,\n"
                "        comments,\n"
                "      });\n"
                "export async function resolveDroidThread(options: {\n"
                "  octokit: Octokits;\n"
                "  owner: string;\n"
                "  repo: string;\n"
                "  prNumber: number;\n"
                "  thread: DroidReviewThread;\n"
                "  head?: string;\n"
                "  reply?: boolean;\n"
                "}): Promise<void> {\n"
                "  if (options.thread.resolved) return;\n"
                "  const reply =\n"
                "    options.reply !== false && options.head\n"
                "      ? fixedReplyBody(options.head)\n"
                "      : undefined;\n"
                "  if (\n"
                "    reply &&\n"
                "    !options.thread.comments.some((comment) => comment.body === reply)\n"
                "  ) {\n"
                "    const response =\n"
                "      await options.octokit.rest.pulls.createReplyForReviewComment({\n"
                "        owner: options.owner,\n"
                "        repo: options.repo,\n"
                "        pull_number: options.prNumber,\n"
                "        comment_id: options.thread.commentId,\n"
                "        body: reply,\n"
                "      });\n"
                "    options.thread.comments.push({\n"
                "      id: response.data.id,\n"
                "      body: reply,\n"
                "      byDroid: true,\n"
                "    });\n"
                "  }\n"
                "}\n"
            )
            post_review = root / ".reports/droid-action/src/entrypoints/github-post-review.ts"
            post_review.parent.mkdir(parents=True)
            post_review.write_text(
                'import { lastFixedIn } from "../core/review/state-retention";\n'
                "async function post() {\n"
                "        let reply =\n"
                "          previous.find((prior) => prior.id === finding.id)?.state !==\n"
                '          "resolved";\n'
                "        if (thread && !thread.resolved)\n"
                "          await optionalGitHubOperation(() => {\n"
                "            const sendReply = reply;\n"
                "            reply = false;\n"
                "            return resolveDroidThread({\n"
                "              octokit,\n"
                "              owner: lifecycle.owner,\n"
                "              repo: lifecycle.repo,\n"
                "              prNumber: lifecycle.prNumber,\n"
                "              thread,\n"
                "              head: finding.fixedIn,\n"
                "              reply: sendReply,\n"
                "            });\n"
                "          }, lifecycleWarning(lifecycle));\n"
                "        if (thread?.resolved) finding.pendingThreadAction = undefined;\n"
                "}\n"
            )
            tag = root / ".reports/droid-action/src/tag/index.ts"
            tag.parent.mkdir(parents=True)
            tag.write_text(
                "async function shouldSkip(context: any): Promise<boolean> {\n"
                "  const { owner, repo } = context.repository;\n"
                "    const comments = await octokit.rest.issues.listComments({\n"
                "      owner, repo,\n"
                "    });\n"
                "  return (\n"
                "        Boolean(owner && repo && comments) &&\n"
                "        state.securityReviewedHead === pr.headRefOid\n"
                "      );\n"
                "}\n"
            )
            action = root / ".reports/droid-action/action.yml"
            action.write_text(
                '          REVIEW_SECURITY_ONLY="${REVIEW_SECURITY_ONLY:-}" \\\n' * 8
                + "        REVIEW_SECURITY_ONLY: ${{ steps.prepare.outputs.review_security_only }}\n" * 8
            )
            result = subprocess.run(
                ["bash", "-euo", "pipefail", "-c", script],
                cwd=root,
                capture_output=True,
                text=True,
                timeout=15,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse(marker.exists(), "PR-controlled pathlib.py executed during workflow patch")
            self.assertIn('options.context.eventAction === "edited"', lifecycle.read_text())
            self.assertIn("options.thread.comments.some((comment) => !comment.byDroid)", lifecycle.read_text())
            self.assertIn('if (context.eventAction === "edited") return false;', tag.read_text())
            self.assertIn("SECURITY_REVIEW_ENABLED: ${{ steps.prepare.outputs.run_security_review }}", action.read_text())

    def requires_retarget_patch_to_support_v14_and_v15_anchors(self):
        script = str(ROOT / "scripts/patch-droid-retarget")
        loader = SourceFileLoader("patch_droid_retarget_versions", script)
        spec = spec_from_loader(loader.name, loader)
        module = module_from_spec(spec)
        loader.exec_module(module)

        def write_fixture(root, tag_snippet, security_indent="        "):
            markers = root / "src/core/review/markers/index.ts"
            markers.parent.mkdir(parents=True, exist_ok=True)
            markers.write_text(
                "type ReviewState = {\n"
                "  securityReviewedHead?: string;\n"
                "};\n"
                '    ...(typeof value.securityReviewedHead === "string" &&\n'
                "    /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/i.test(value.securityReviewedHead)\n"
                "      ? { securityReviewedHead: value.securityReviewedHead }\n"
                "      : {}),\n"
                '    ...(data.pendingThreadAction === "resolve" ||\n'
                '    data.pendingThreadAction === "reopen"\n'
                "      ? { pendingThreadAction: data.pendingThreadAction }\n"
                "      : {}),\n"
                "        ...(finding.fixedIn ? { fixedIn: finding.fixedIn } : {}),\n"
            )
            types_file = root / "src/core/review/validated/types.ts"
            types_file.parent.mkdir(parents=True, exist_ok=True)
            types_file.write_text(
                "export type F = {\n"
                '  pendingThreadAction?: "resolve" | "reopen";\n'
                "};\n"
            )
            retention = root / "src/core/review/state-retention.ts"
            retention.write_text(
                "export const c = (finding: any) => ({\n"
                "    ...(finding.pendingThreadAction\n"
                "      ? { pendingThreadAction: finding.pendingThreadAction }\n"
                "      : {}),\n"
                "});\n"
            )
            lifecycle = root / "src/github/operations/review-lifecycle.ts"
            lifecycle.parent.mkdir(parents=True, exist_ok=True)
            lifecycle.write_text(
                "function review() {\n"
                "  const plan = planIncrementalReview({\n"
                "    full: options.full,\n"
                "  });\n"
                "  run({ full: options.full, });\n"
                "  if (\n"
                "    !failed &&\n"
                "    !run.superseded &&\n"
                "    run.securityOnly\n"
                "  )\n"
                "    run.state.securityReviewedHead = run.head;\n"
                "}\n"
                "  /** Whether Droid, not a person, resolved the thread. */\n"
                "  resolvedByDroid?: boolean;\n"
                "};\n"
                "      const comments = node.comments.nodes.map(toComment);\n"
                "      let commentPage = node.comments.pageInfo;\n"
                "      const seenCursors = new Set<string>();\n"
                "      while (commentPage?.hasNextPage) {\n"
                "        const after = commentPage.endCursor;\n"
                "        if (!after || seenCursors.has(after))\n"
                "          throw new Error(\n"
                '            "GitHub did not provide a new review-comment page cursor.",\n'
                "          );\n"
                "        seenCursors.add(after);\n"
                "        const next = await options.octokit.graphql<{\n"
                "          node: {\n"
                "            comments: {\n"
                "              nodes: Array<\n"
                "                Pick<\n"
                '                  ThreadNode["comments"]["nodes"][number],\n'
                '                  "databaseId" | "body" | "author"\n'
                "                >\n"
                "              >;\n"
                "              pageInfo: { hasNextPage: boolean; endCursor: string | null };\n"
                "            };\n"
                "          };\n"
                "        }>(\n"
                "          `query DroidReviewThreadComments($id:ID!,$cursor:String!) {\n"
                "            node(id:$id) { ... on PullRequestReviewThread { comments(first:100,after:$cursor) {\n"
                "              nodes { databaseId body author { __typename login ... on User { databaseId } ... on Bot { databaseId } } } pageInfo { hasNextPage endCursor }\n"
                "            } } }\n"
                "          }`,\n"
                "          { id: node.id, cursor: after },\n"
                "        );\n"
                "        comments.push(...next.node.comments.nodes.map(toComment));\n"
                "        commentPage = next.node.comments.pageInfo;\n"
                "      }\n"
                "        resolvedByDroid: node.isResolved && byDroid(node.resolvedBy),\n"
                "        url: root.url,\n"
                "        findingId: marker.id,\n"
                "        comments,\n"
                "      });\n"
                "export async function resolveDroidThread(options: {\n"
                "  octokit: Octokits;\n"
                "  owner: string;\n"
                "  repo: string;\n"
                "  prNumber: number;\n"
                "  thread: DroidReviewThread;\n"
                "  head?: string;\n"
                "  reply?: boolean;\n"
                "}): Promise<void> {\n"
                "  if (options.thread.resolved) return;\n"
                "  const reply =\n"
                "    options.reply !== false && options.head\n"
                "      ? fixedReplyBody(options.head)\n"
                "      : undefined;\n"
                "  if (\n"
                "    reply &&\n"
                "    !options.thread.comments.some((comment) => comment.body === reply)\n"
                "  ) {\n"
                "    const response =\n"
                "      await options.octokit.rest.pulls.createReplyForReviewComment({\n"
                "        owner: options.owner,\n"
                "        repo: options.repo,\n"
                "        pull_number: options.prNumber,\n"
                "        comment_id: options.thread.commentId,\n"
                "        body: reply,\n"
                "      });\n"
                "    options.thread.comments.push({\n"
                "      id: response.data.id,\n"
                "      body: reply,\n"
                "      byDroid: true,\n"
                "    });\n"
                "  }\n"
                "}\n"
            )
            post_review = root / "src/entrypoints/github-post-review.ts"
            post_review.parent.mkdir(parents=True, exist_ok=True)
            post_review.write_text(
                'import { lastFixedIn } from "../core/review/state-retention";\n'
                "async function post() {\n"
                "        let reply =\n"
                "          previous.find((prior) => prior.id === finding.id)?.state !==\n"
                '          "resolved";\n'
                "        if (thread && !thread.resolved)\n"
                "          await optionalGitHubOperation(() => {\n"
                "            const sendReply = reply;\n"
                "            reply = false;\n"
                "            return resolveDroidThread({\n"
                "              octokit,\n"
                "              owner: lifecycle.owner,\n"
                "              repo: lifecycle.repo,\n"
                "              prNumber: lifecycle.prNumber,\n"
                "              thread,\n"
                "              head: finding.fixedIn,\n"
                "              reply: sendReply,\n"
                "            });\n"
                "          }, lifecycleWarning(lifecycle));\n"
                "        if (thread?.resolved) finding.pendingThreadAction = undefined;\n"
                "}\n"
            )
            close_indent = security_indent[:-2]
            tag = root / "src/tag/index.ts"
            tag.parent.mkdir(parents=True, exist_ok=True)
            tag.write_text(
                "async function shouldSkip(context: any): Promise<boolean> {\n"
                "  const { owner, repo } = context.repository;\n"
                f"{tag_snippet}"
                "  return (\n"
                "        Boolean(owner && repo && comments) &&\n"
                f"{security_indent}state.securityReviewedHead === pr.headRefOid\n"
                f"{close_indent});\n"
                "}\n"
            )
            (root / "action.yml").write_text(
                '          REVIEW_SECURITY_ONLY="${REVIEW_SECURITY_ONLY:-}" \\\n' * 8
                + "        REVIEW_SECURITY_ONLY: ${{ steps.prepare.outputs.review_security_only }}\n" * 8
            )
            return tag

        v14_line = "    const comments = await octokit.rest.issues.listComments({\n"
        v15_line = "    for await (const comments of iterateCommentPages((pagination) =>\n"
        with tempfile.TemporaryDirectory() as tmp:
            v14_dir = Path(tmp) / "v14"
            v14_tag = write_fixture(v14_dir, v14_line, "        ")
            module.apply_patch(v14_dir)
            self.assertIn("octokit.rest.pulls.get", v14_tag.read_text())

            v15_dir = Path(tmp) / "v15"
            v15_tag = write_fixture(v15_dir, v15_line, "          ")
            module.apply_patch(v15_dir)
            self.assertIn("octokit.rest.pulls.get", v15_tag.read_text())
            self.assertIn("iterateCommentPages", v15_tag.read_text())

            neither_dir = Path(tmp) / "neither"
            write_fixture(neither_dir, "    const comments = [];\n")
            with self.assertRaisesRegex(ValueError, "found 0"):
                module.apply_patch(neither_dir)

            both_dir = Path(tmp) / "both"
            write_fixture(both_dir, v14_line + v15_line)
            with self.assertRaisesRegex(ValueError, "found 2"):
                module.apply_patch(both_dir)

    def requires_claude_fallback_invocation_to_match_trusted_helper_cli(self):
        review = (WORKFLOWS / "droid-review.yml").read_text()
        match = re.search(
            r"- name: Run Claude Code Review Fallback\n"
            r".*?\n\s+run: \|\n((?:          [^\n]*\n)+)",
            review,
            re.S,
        )
        self.assertIsNotNone(match)
        script_body = "\n".join(line[10:] for line in match[1].splitlines())
        self.assertIn("python3 -I ", script_body)
        claude_bytes = (ROOT / "scripts/claude-review").read_bytes()
        claude_digest = hashlib.sha256(claude_bytes).hexdigest()
        self.assertIn(f'expected="{claude_digest}"', script_body)

        inv_match = re.search(r'(python3 -I "\$script"(?:[^\n]*\\\n)*[^\n]+)', script_body)
        self.assertIsNotNone(inv_match)
        flat_cmd = inv_match[1].replace("\\\n", " ")
        tokens = shlex.split(flat_cmd)
        self.assertEqual(tokens[:3], ["python3", "-I", "$script"])
        substitutions = {
            "$PR_NUMBER": "229",
            "${{ github.repository }}": "LesserLasagna/Crust",
            "$HEAD_SHA": "a" * 40,
            "$reason": "bun_setup_failed",
        }
        argv = [substitutions.get(tok, tok) for tok in tokens[3:]]

        loader = SourceFileLoader("claude_review_cli_contract", str(ROOT / "scripts/claude-review"))
        spec = spec_from_loader(loader.name, loader)
        claude_mod = module_from_spec(spec)
        loader.exec_module(claude_mod)

        parsed = claude_mod.parse_args(argv)
        self.assertEqual(parsed.pr, "229")
        self.assertEqual(parsed.repo, "LesserLasagna/Crust")
        self.assertEqual(parsed.head_sha, "a" * 40)
        self.assertEqual(parsed.trusted_root, ".reports/review-base")
        self.assertEqual(parsed.reason, "bun_setup_failed")

    def requires_verified_bun_download_to_reject_checksum_mismatch(self):
        review = (WORKFLOWS / "droid-review.yml").read_text()
        verify = job(self.text, "verify-droid-retarget")
        review_ver = re.search(
            r"https://github\.com/oven-sh/bun/releases/download/bun-v([0-9]+\.[0-9]+\.[0-9]+)/\$\{asset\}\.zip",
            review,
        )
        verify_ver = re.search(r"(?m)^\s*bun-version:\s*([0-9]+\.[0-9]+\.[0-9]+)\s*$", verify)
        self.assertIsNotNone(review_ver)
        self.assertIsNotNone(verify_ver)
        self.assertEqual(review_ver[1], verify_ver[1])
        bun_version = review_ver[1]

        match = re.search(
            r"- name: Setup Bun\n"
            r".*?\n\s+run: \|\n((?:          [^\n]*\n)+)",
            review,
            re.S,
        )
        self.assertIsNotNone(match)
        script_body = "\n".join(line[10:] for line in match[1].splitlines()) + "\n"
        digests = dict(re.findall(r'asset="(bun-linux-x64(?:-baseline)?)"\n\s*expected="([0-9a-f]{64})"', script_body))
        self.assertEqual(set(digests.keys()), {"bun-linux-x64", "bun-linux-x64-baseline"})

        with tempfile.TemporaryDirectory(prefix="crust-bun-setup-") as tmp:
            root = Path(tmp)
            fake_bin = root / "bin"
            fake_bin.mkdir()
            fixtures = root / "fixtures"
            fixtures.mkdir()
            for asset in digests:
                zip_path = fixtures / f"{asset}.zip"
                with zipfile.ZipFile(zip_path, "w") as zf:
                    zf.writestr(f"{asset}/bun", "#!/bin/sh\necho fake-bun\n")

            mode_file = root / "sha_mode"
            curl_argv_file = root / "curl_argv.json"
            sha_argv_file = root / "sha_argv.json"
            unzip_argv_file = root / "unzip_argv.json"
            (fake_bin / "curl").write_text(
                "#!/usr/bin/env python3\n"
                "import json, shutil, sys\n"
                "from pathlib import Path\n"
                "args = sys.argv[1:]\n"
                f"Path({str(curl_argv_file)!r}).write_text(json.dumps(args))\n"
                "out = Path(args[args.index('-o') + 1])\n"
                "url = [a for a in args if a.startswith('https://')][0]\n"
                "name = url.rsplit('/', 1)[1]\n"
                f"shutil.copyfile(Path({str(fixtures)!r}) / name, out)\n"
            )
            (fake_bin / "curl").chmod(0o755)
            (fake_bin / "sha256sum").write_text(
                "#!/usr/bin/env python3\n"
                "import json, sys\n"
                "from pathlib import Path\n"
                f"Path({str(sha_argv_file)!r}).write_text(json.dumps(sys.argv[1:]))\n"
                f"mode = Path({str(mode_file)!r}).read_text().strip()\n"
                f"digests = {digests!r}\n"
                "target = Path(sys.argv[1])\n"
                "asset = target.name.removesuffix('.zip')\n"
                "digest = digests[asset] if mode == 'match' else '0' * 64\n"
                "print(f'{digest}  {target}')\n"
            )
            (fake_bin / "sha256sum").chmod(0o755)
            (fake_bin / "unzip").write_text(
                "#!/usr/bin/env python3\n"
                "import json, sys, zipfile\n"
                "from pathlib import Path\n"
                f"Path({str(unzip_argv_file)!r}).write_text(json.dumps(sys.argv[1:]))\n"
                "args = [a for a in sys.argv[1:] if a not in ('-q', '-o')]\n"
                "d_idx = args.index('-d')\n"
                "dest = Path(args[d_idx + 1])\n"
                "zip_path, member = args[0], args[1]\n"
                "with zipfile.ZipFile(zip_path) as zf:\n"
                "    zf.extract(member, dest)\n"
            )
            (fake_bin / "unzip").chmod(0o755)

            def run_setup(mode: str):
                mode_file.write_text(mode)
                for p in (curl_argv_file, sha_argv_file, unzip_argv_file):
                    if p.exists():
                        p.unlink()
                runner_temp = root / f"runner-{mode}"
                runner_temp.mkdir(exist_ok=True)
                gh_out = root / f"gh-out-{mode}"
                gh_out.write_text("")
                env = os.environ.copy()
                env["PATH"] = f"{fake_bin}:{Path(sys.executable).parent}:{env.get('PATH', '/usr/bin:/bin')}"
                env["RUNNER_TEMP"] = str(runner_temp)
                env["GITHUB_OUTPUT"] = str(gh_out)
                proc = subprocess.run(
                    ["bash", "-euo", "pipefail", "-c", script_body],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=15,
                )
                return proc, gh_out.read_text(), runner_temp

            bad_proc, bad_out, bad_temp = run_setup("mismatch")
            self.assertNotEqual(bad_proc.returncode, 0)
            self.assertIn("::error::Bun release archive checksum mismatch", bad_proc.stdout)
            self.assertFalse(unzip_argv_file.exists(), "unzip ran despite checksum mismatch")
            self.assertEqual(bad_out, "", "bun-path was published despite checksum mismatch")
            bad_curl_argv = json.loads(curl_argv_file.read_text())
            bad_dest = Path(bad_curl_argv[-1])
            bad_asset = bad_dest.name.removesuffix(".zip")
            self.assertIn(bad_asset, digests)
            self.assertTrue(bad_dest.is_relative_to(bad_temp))
            self.assertEqual(
                bad_curl_argv,
                [
                    "-fsSL",
                    "--retry",
                    "3",
                    "--retry-delay",
                    "2",
                    "--max-time",
                    "60",
                    f"https://github.com/oven-sh/bun/releases/download/bun-v{bun_version}/{bad_asset}.zip",
                    "-o",
                    str(bad_dest),
                ],
            )
            self.assertEqual(json.loads(sha_argv_file.read_text()), [str(bad_dest)])

            ok_proc, ok_out, ok_temp = run_setup("match")
            self.assertEqual(ok_proc.returncode, 0, ok_proc.stderr)
            self.assertTrue(unzip_argv_file.exists())
            self.assertRegex(ok_out, r"^bun-path=.+/bun-linux-x64(?:-baseline)?/bun\n$")
            bun_path = Path(ok_out.strip().split("=", 1)[1])
            self.assertTrue(bun_path.is_file())
            self.assertEqual(stat.S_IMODE(bun_path.stat().st_mode), 0o755)
            self.assertEqual(list(ok_temp.rglob("*.zip")), [])
            ok_curl_argv = json.loads(curl_argv_file.read_text())
            ok_dest = Path(ok_curl_argv[-1])
            ok_asset = ok_dest.name.removesuffix(".zip")
            self.assertEqual(
                ok_curl_argv,
                [
                    "-fsSL",
                    "--retry",
                    "3",
                    "--retry-delay",
                    "2",
                    "--max-time",
                    "60",
                    f"https://github.com/oven-sh/bun/releases/download/bun-v{bun_version}/{ok_asset}.zip",
                    "-o",
                    str(ok_dest),
                ],
            )
            self.assertEqual(json.loads(sha_argv_file.read_text()), [str(ok_dest)])
            self.assertEqual(
                json.loads(unzip_argv_file.read_text()),
                ["-q", "-o", str(ok_dest), f"{ok_asset}/bun", "-d", str(ok_dest.parent)],
            )

    def requires_dependabot_to_ignore_droid_action(self):
        dependabot = (ROOT / ".github/dependabot.yml").read_text()
        self.assertIn('dependency-name: "Factory-AI/droid-action"', dependabot)

def load_tests(loader, tests, pattern):
    return unittest.TestSuite(
        FeaturePipelineWorkflowTests(name) for name in dir(FeaturePipelineWorkflowTests)
        if name.startswith(("authorizes_", "serializes_", "rejects_", "requires_", "isolates_"))
    )


if __name__ == "__main__":
    unittest.main()
