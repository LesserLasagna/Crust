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
const nextHead = "d".repeat(40);
const olderHead = "e".repeat(40);
const base = "b".repeat(40);
const oldBase = "c".repeat(40);
let currentState = {
  head, base, securityReviewedHead: head, securityReviewedBase: base, diffHash: "same", findings: [],
};
let liveBase = base;
const plan = load("core/review/incremental.ts", "planIncrementalReview", {});
const identical = load("core/review/incremental.ts", "identicalReviewDiffSkipReason", {});
const noop = async () => {};
function loadLifecycle(env = {}) {
  return load("github/operations/review-lifecycle.ts", "prepareReviewLifecycle", {
    process: { env }, Date, console,
    validatedRunAttempt: () => "1",
    findReviewSummary: async () => ({ id: 1, body: JSON.stringify(currentState) }),
    decodeReviewState: JSON.parse,
    isManualReviewRequest: () => false,
    stripReviewSessionMarkers: value => value,
    planIncrementalReview: plan,
    lifecycleWarning: () => () => {},
    GITHUB_SERVER_URL: "https://github.com",
    reviewJobUrl: () => "",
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
}
const security = load("tag/index.ts", "hasExistingSecurityReview", {
  console,
  fetchPRBranchData: async () => ({ headRefOid: head }),
  DROID_APP_BOT_ID: 1,
  decodeReviewState: JSON.parse,
  hasSummaryMarker: () => true,
  iterateCommentPages: async function* (fetch) {
    yield (await fetch({ per_page: 100, page: 1 })).data;
  },
});
let pullsGetCalls = 0;
const octokit = {
  rest: {
    pulls: {
      get: async () => {
        pullsGetCalls += 1;
        return { data: { base: { sha: liveBase }, head: { sha: head } } };
      },
    },
    issues: {
      listComments: async () => ({ data: [{
        user: { id: 1, type: "Bot" }, body: JSON.stringify(currentState),
      }] }),
    },
  },
  graphql: async () => ({ viewer: { login: "factory-droid[bot]" } }),
};

// 1. Same-head reuse vs edited retarget vs canceled retarget vs stale-webhook rerun vs unpatched manual rebind
const lifecycle = loadLifecycle({ SECURITY_REVIEW_ENABLED: "true" });
for (const {
  label, eventAction, stateBase, securityBase, webhookBase, currentLiveBase, expectFull,
} of [
  {
    label: "same-base sync",
    eventAction: "synchronize", stateBase: base, securityBase: base, webhookBase: base, currentLiveBase: base, expectFull: false,
  },
  {
    label: "edited retarget",
    eventAction: "edited", stateBase: base, securityBase: base, webhookBase: base, currentLiveBase: base, expectFull: true,
  },
  {
    label: "canceled retarget sync",
    eventAction: "synchronize", stateBase: oldBase, securityBase: oldBase, webhookBase: base, currentLiveBase: base, expectFull: true,
  },
  {
    label: "stale-webhook rerun after retarget",
    eventAction: "synchronize", stateBase: oldBase, securityBase: oldBase, webhookBase: oldBase, currentLiveBase: base, expectFull: true,
  },
  {
    label: "unpatched manual review stripped securityReviewedBase after retarget",
    eventAction: "synchronize", stateBase: base, securityBase: undefined, webhookBase: base, currentLiveBase: base, expectFull: true,
  },
  {
    label: "securityReviewedBase disagrees with live base",
    eventAction: "synchronize", stateBase: base, securityBase: oldBase, webhookBase: base, currentLiveBase: base, expectFull: true,
  },
]) {
  currentState = {
    head, base: stateBase, securityReviewedHead: head, diffHash: "same", findings: [],
    ...(securityBase ? { securityReviewedBase: securityBase } : {}),
  };
  liveBase = currentLiveBase;
  const context = {
    repository: { owner: "owner", repo: "repo" },
    entityNumber: 7, runId: "2", eventAction,
    payload: { pull_request: { base: { sha: webhookBase } } },
    inputs: { reviewConfig: {
      review_incremental: true, review_summary: "off", review_max_auto_runs: 0,
    } },
  };
  const result = await lifecycle({ context, octokit, headSha: head, baseSha: currentLiveBase });
  const skip = identical({
    full: result.run.full, incrementalUsed: false,
    empty: false, hash: "same", previousHash: "same", previousHead: head,
  });
  const callsBefore = pullsGetCalls;
  const reusedSecurity = await security(octokit, context);
  if (eventAction !== "edited") {
    assert.equal(pullsGetCalls, callsBefore + 1, `${label}: must query live PR base via pulls.get`);
  }
  if (expectFull) {
    assert.equal(result.skipReason, undefined, `${label}: must not skip`);
    assert.equal(result.incrementalBaseSha, undefined, `${label}: must not run incrementally`);
    assert.equal(skip, undefined, `${label}: must not skip identical diff`);
    assert.equal(reusedSecurity, false, `${label}: must not reuse security`);
  } else {
    assert.match(result.skipReason, /No new changes/, `${label}: expected same-head skip`);
    assert.match(skip, /No new changes/, `${label}: expected identical-diff skip`);
    assert.equal(reusedSecurity, true, `${label}: expected security reuse`);
    assert.equal(result.run.state.securityReviewedHead, head, `${label}: expected security receipt preserved`);
    assert.equal(result.run.state.securityReviewedBase, base, `${label}: expected security base preserved`);
  }
}

// 1b. Missing pulls.get on octokit must fail closed (never silently reuse a security receipt)
currentState = {
  head, base, securityReviewedHead: head, securityReviewedBase: base, diffHash: "same", findings: [],
};
const minimalOctokit = {
  rest: {
    issues: octokit.rest.issues,
  },
  graphql: octokit.graphql,
};
const syncContext = {
  repository: { owner: "owner", repo: "repo" },
  entityNumber: 7, runId: "3", eventAction: "synchronize",
  payload: { pull_request: { base: { sha: base } } },
  inputs: { reviewConfig: {
    review_incremental: true, review_summary: "off", review_max_auto_runs: 0,
  } },
};
assert.equal(
  await security(minimalOctokit, syncContext),
  false,
  "hasExistingSecurityReview must fail closed when live pulls.get is unavailable",
);

// 2. Code-only prior review or base-mismatched/missing securityReviewedBase cannot be inherited as incremental baseline
liveBase = base;
for (const { label, priorSecurityHead, priorSecurityBase, expectIncremental } of [
  { label: "matching security head and base", priorSecurityHead: head, priorSecurityBase: base, expectIncremental: true },
  { label: "missing security head", priorSecurityHead: undefined, priorSecurityBase: undefined, expectIncremental: false },
  { label: "stale security head", priorSecurityHead: olderHead, priorSecurityBase: base, expectIncremental: false },
  { label: "missing securityReviewedBase (unpatched writer)", priorSecurityHead: head, priorSecurityBase: undefined, expectIncremental: false },
  { label: "mismatched securityReviewedBase", priorSecurityHead: head, priorSecurityBase: oldBase, expectIncremental: false },
]) {
  currentState = {
    head, base, diffHash: "prev", findings: [],
    ...(priorSecurityHead ? { securityReviewedHead: priorSecurityHead } : {}),
    ...(priorSecurityBase ? { securityReviewedBase: priorSecurityBase } : {}),
  };
  const result = await lifecycle({ context: syncContext, octokit, headSha: nextHead, baseSha: base });
  if (expectIncremental) {
    assert.equal(result.incrementalBaseSha, head, `${label}: valid security baseline should allow incremental review`);
    assert.equal(result.run.full, false, `${label}: should not force full`);
  } else {
    assert.equal(result.incrementalBaseSha, undefined, `${label}: must not reuse unverified security baseline`);
    assert.equal(result.run.full, true, `${label}: must force full combined review`);
  }
}

// 3. Code-only review on a changed base must invalidate stale securityReviewedHead and securityReviewedBase
const codeOnlyLifecycle = loadLifecycle({});
currentState = {
  head, base: oldBase, securityReviewedHead: head, securityReviewedBase: oldBase, diffHash: "prev", findings: [],
};
const codeOnlyResult = await codeOnlyLifecycle({ context: syncContext, octokit, headSha: head, baseSha: base });
assert.equal(codeOnlyResult.run.full, true, "code-only review on changed base must force full");
assert.equal(codeOnlyResult.run.state.securityReviewedHead, undefined, "code-only review on changed base must clear stale security head");
assert.equal(codeOnlyResult.run.state.securityReviewedBase, undefined, "code-only review on changed base must clear stale security base");

// 4. markers/index.ts encodes and decodes securityReviewedBase while rejecting malformed values
const markersSource = readFileSync(`${root}/src/core/review/markers/index.ts`, "utf8");
assert.ok(markersSource.includes("securityReviewedBase?: string;"), "ReviewState type must declare securityReviewedBase");
assert.ok(
  markersSource.includes("? { securityReviewedBase: value.securityReviewedBase }"),
  "decodeReviewState must validate and decode securityReviewedBase",
);

// 5. action.yml forwards trusted SECURITY_REVIEW_ENABLED to all 8 frozen review publisher steps
const actionText = readFileSync(`${root}/action.yml`, "utf8");
assert.equal(
  actionText.split('SECURITY_REVIEW_ENABLED="${SECURITY_REVIEW_ENABLED:-}" \\').length - 1,
  8,
  "every frozen review publisher env -i allowlist must forward SECURITY_REVIEW_ENABLED",
);
assert.equal(
  actionText.split("SECURITY_REVIEW_ENABLED: ${{ steps.prepare.outputs.run_security_review }}").length - 1,
  8,
  "every frozen review publisher step must bind SECURITY_REVIEW_ENABLED to steps.prepare.outputs.run_security_review",
);

// 6. finishReviewLifecycle trusts only SECURITY_REVIEW_ENABLED, binds both head and base, and guards base drift
for (const {
  label, envEnabled, summaryEnabled, error, pullRequestBase, initialSecurityHead, initialSecurityBase,
  expectedHead, expectedBase,
} of [
  {
    label: "trusted dual review stamps head and base",
    envEnabled: "true", summaryEnabled: false, error: undefined, pullRequestBase: base,
    initialSecurityHead: undefined, initialSecurityBase: undefined,
    expectedHead: head, expectedBase: base,
  },
  {
    label: "mid-run base drift withholds securityReviewedBase",
    envEnabled: "true", summaryEnabled: true, error: undefined, pullRequestBase: oldBase,
    initialSecurityHead: undefined, initialSecurityBase: undefined,
    expectedHead: head, expectedBase: undefined,
  },
  {
    label: "untrusted summary.security.enabled cannot stamp receipt",
    envEnabled: "false", summaryEnabled: true, error: undefined, pullRequestBase: base,
    initialSecurityHead: undefined, initialSecurityBase: undefined,
    expectedHead: undefined, expectedBase: undefined,
  },
  {
    label: "failed dual review does not stamp receipt",
    envEnabled: "true", summaryEnabled: true, error: "failed", pullRequestBase: base,
    initialSecurityHead: undefined, initialSecurityBase: undefined,
    expectedHead: undefined, expectedBase: undefined,
  },
  {
    label: "code-only finish on new base clears stale securityReviewedBase",
    envEnabled: "false", summaryEnabled: false, error: undefined, pullRequestBase: base,
    initialSecurityHead: head, initialSecurityBase: oldBase,
    expectedHead: undefined, expectedBase: undefined,
  },
]) {
  const finish = load("github/operations/review-lifecycle.ts", "finishReviewLifecycle", {
    process: { env: { SECURITY_REVIEW_ENABLED: envEnabled } }, Date,
    lifecycleWarning: () => () => {},
    reviewJobUrl: () => "",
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
    unlistedFindingCount: () => 0,
    updateReviewCheck: noop,
    checkClient: value => value,
    saveReviewLifecycle: noop,
  });
  const run = {
    owner: "owner", repo: "repo", head, base,
    pullRequest: { title: "t", body: "", baseSha: pullRequestBase },
    startedAt: new Date().toISOString(), completed: false, superseded: false,
    securityOnly: false, checkId: 1, commentId: 0, steps: [],
    state: {
      head, findings: [],
      ...(initialSecurityHead ? { securityReviewedHead: initialSecurityHead } : {}),
      ...(initialSecurityBase ? { securityReviewedBase: initialSecurityBase } : {}),
    },
  };
  await finish({
    octokit,
    run,
    input: { state: "clean", summary: { security: { enabled: summaryEnabled } } },
    error,
  });
  assert.equal(run.state.securityReviewedHead, expectedHead, `${label}: securityReviewedHead mismatch`);
  assert.equal(run.state.securityReviewedBase, expectedBase, `${label}: securityReviewedBase mismatch`);
}
console.log("pinned action: base-bound securityReviewedBase, strict pulls.get, unpatched-writer guard, and trusted SECURITY_REVIEW_ENABLED regressions passed");
