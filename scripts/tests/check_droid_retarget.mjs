import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import { resolve } from "node:path";
import vm from "node:vm";

const root = resolve(process.argv[2]);
function load(relative, name, scope) {
  const source = stripTypeScriptTypes(readFileSync(`${root}/src/${relative}`, "utf8"));
  const match = source.match(new RegExp(`(?:export )?((?:async )?function ${name}\\([\\s\\S]*?^})`, "m"));
  assert.ok(match, `missing upstream function ${name}`);
  return vm.runInNewContext(`(${match[1]})`, scope);
}

const head = "a".repeat(40);
const state = { head, securityReviewedHead: head, diffHash: "same", findings: [] };
const plan = load("core/review/incremental.ts", "planIncrementalReview", {});
const identical = load("core/review/incremental.ts", "identicalReviewDiffSkipReason", {});
const noop = async () => {};
const lifecycle = load("github/operations/review-lifecycle.ts", "prepareReviewLifecycle", {
  process: { env: {} }, Date, console,
  validatedRunAttempt: () => "1",
  findReviewSummary: async () => ({ id: 1, body: JSON.stringify(state) }),
  decodeReviewState: JSON.parse,
  isManualReviewRequest: () => false,
  stripReviewSessionMarkers: value => value,
  planIncrementalReview: plan,
  lifecycleWarning: () => () => {},
  GITHUB_SERVER_URL: "https://github.com",
  createReviewCheck: noop,
  checkClient: value => value,
  createEyes: noop,
  renderReviewSummary: () => "",
  sessionMarker: () => "",
  core: { setOutput() {} },
  saveReviewLifecycle: noop,
  finishReviewLifecycle: noop,
  advanceReviewLifecycle: noop,
});
const security = load("tag/index.ts", "hasExistingSecurityReview", {
  console,
  fetchPRBranchData: async () => ({ headRefOid: head }),
  DROID_APP_BOT_ID: 1,
  decodeReviewState: JSON.parse,
  hasSummaryMarker: () => true,
});
const octokit = {
  rest: { issues: {
    listComments: async () => ({ data: [{
      user: { id: 1, type: "Bot" }, body: JSON.stringify(state),
    }] }),
  } },
  graphql: async () => ({ viewer: { login: "factory-droid[bot]" } }),
};
for (const eventAction of ["synchronize", "edited"]) {
  const context = {
    repository: { owner: "owner", repo: "repo" },
    entityNumber: 7, runId: "2", eventAction,
    inputs: { reviewConfig: {
      review_incremental: true, review_summary: "off", review_max_auto_runs: 0,
    } },
  };
  const result = await lifecycle({ context, octokit, headSha: head, baseSha: "b".repeat(40) });
  const skip = identical({
    full: result.run.full, incrementalUsed: false,
    empty: false, hash: "same", previousHash: "same", previousHead: head,
  });
  const reusedSecurity = await security(octokit, context);
  if (eventAction === "edited") {
    assert.equal(result.skipReason, undefined, "retarget must not skip the same reviewed head");
    assert.equal(result.incrementalBaseSha, undefined);
    assert.equal(skip, undefined, "retarget must not skip an identical diff");
    assert.equal(reusedSecurity, false, "retarget must not reuse head-only security results");
  } else {
    assert.match(result.skipReason, /No new changes/);
    assert.match(skip, /No new changes/);
    assert.equal(reusedSecurity, true);
  }
}
const finish = load("github/operations/review-lifecycle.ts", "finishReviewLifecycle", {
  process: { env: {} }, Date,
  lifecycleWarning: () => () => {},
  redactCredentials: value => value,
  renderReviewSummary: () => "",
  reviewConfigFromEnvironment: () => ({
    review_summary: "off",
    review_reactions: false,
    fail_on_severity: "none",
    security_block_on_critical: true,
    security_block_on_high: false,
  }),
  reviewCheckConclusion: () => "success",
  renderCheckRun: () => ({ title: "", summary: "", text: "" }),
  updateReviewCheck: noop,
  checkClient: value => value,
  saveReviewLifecycle: noop,
});
for (const { enabled, error, expected } of [
  { enabled: true, error: undefined, expected: head },
  { enabled: false, error: undefined, expected: undefined },
  { enabled: true, error: "failed", expected: undefined },
]) {
  const run = {
    owner: "owner", repo: "repo", head, base: "b".repeat(40),
    startedAt: new Date().toISOString(), completed: false, superseded: false,
    securityOnly: false, checkId: 1, commentId: 0, steps: [],
    state: { head, findings: [] },
  };
  await finish({
    octokit,
    run,
    input: { state: "clean", summary: { security: { enabled } } },
    error,
  });
  assert.equal(
    run.state.securityReviewedHead,
    expected,
    `securityReviewedHead mismatch for enabled=${enabled} error=${error}`,
  );
}
console.log("pinned action: same-head, identical-diff, security retarget and securityReviewedHead regressions passed");
