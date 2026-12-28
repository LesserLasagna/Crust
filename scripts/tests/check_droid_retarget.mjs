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

// 7. resolveDroidThread refreshes live participants before auto-resolution and fails closed on human replies or incomplete reads
{
  const droidAuthor = { __typename: "Bot", login: "factory-droid", databaseId: 138933559 };
  const humanAuthor = { __typename: "User", login: "maintainer", databaseId: 42 };
  const markerBody = `<!-- droid-finding:v1 {"id":"f-live","sev":"P1"} -->`;
  const viewerLoginFn = load("github/operations/review-lifecycle.ts", "viewerLogin", {});
  const trustedAuthorFn = load("github/operations/review-lifecycle.ts", "trustedAuthor", {
    process: { env: {} },
    DROID_APP_BOT_ID: 138933559,
  });
  const listThreadsFn = load("github/operations/review-lifecycle.ts", "listDroidThreads", {
    viewerLogin: viewerLoginFn,
    trustedAuthor: trustedAuthorFn,
    decodeFindingMarker: (body) => (body.includes("f-live") ? { id: "f-live", sev: "P1" } : null),
  });
  const resolveThread = load("github/operations/review-lifecycle.ts", "resolveDroidThread", {
    fixedReplyBody: (sha) => `Fixed in ${sha}.`,
    listDroidThreads: listThreadsFn,
  });

  let replies = 0;
  let resolves = 0;
  let liveNodes = [];
  let failThreadRead = false;
  let truncateCommentCursor = false;
  const resolveOctokit = {
    rest: {
      pulls: {
        createReplyForReviewComment: async () => {
          replies += 1;
          return { data: { id: 900 + replies } };
        },
      },
    },
    graphql: async (query) => {
      if (query.includes("DroidViewer")) return { viewer: { login: "factory-droid[bot]" } };
      if (query.includes("DroidReviewThreads")) {
        if (failThreadRead) throw new Error("GraphQL refresh unavailable");
        return {
          repository: {
            pullRequest: {
              reviewThreads: {
                nodes: liveNodes,
                pageInfo: { hasNextPage: false, endCursor: null },
              },
            },
          },
        };
      }
      if (query.includes("DroidReviewThreadComments")) {
        if (truncateCommentCursor) {
          return { node: { comments: { nodes: [], pageInfo: { hasNextPage: true, endCursor: null } } } };
        }
        return { node: { comments: { nodes: [], pageInfo: { hasNextPage: false, endCursor: null } } } };
      }
      resolves += 1;
      return { resolveReviewThread: { thread: { id: "T", isResolved: true } } };
    },
  };

  // 7a. Snapshot already contains a human reply -> neither reply nor resolve
  const humanThread = {
    nodeId: "T_human", commentId: 10, resolved: false,
    comments: [
      { id: 10, body: markerBody, byDroid: true },
      { id: 11, body: "Maintainer objection", byDroid: false },
    ],
  };
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: humanThread, head, reply: true,
  });
  assert.equal(humanThread.resolved, false, "auto-resolve must not resolve a human-participated thread");
  assert.equal(replies, 0, "auto-resolve must not reply on a human-participated thread");
  assert.equal(resolves, 0, "auto-resolve must not call resolveReviewThread on a human-participated thread");

  // 7b. Empty snapshot fails closed
  const emptyThread = { nodeId: "T_empty", commentId: 12, resolved: false, comments: [] };
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: emptyThread, head, reply: true,
  });
  assert.equal(emptyThread.resolved, false, "auto-resolve must fail closed on empty thread comments");
  assert.equal(resolves, 0, "auto-resolve must not resolve empty thread comments");

  // 7c. Bot-only listed snapshot, then maintainer replies during awaited diff fetch before resolution
  liveNodes = [{
    id: "T_race", isResolved: false, path: "src/a.ts", line: 3,
    comments: {
      nodes: [{ databaseId: 20, body: markerBody, url: "https://github.com/o/r/pull/7#discussion_r20", author: droidAuthor }],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  }];
  const [listedRaceThread] = await listThreadsFn({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
  });
  assert.equal(listedRaceThread.comments.every((c) => c.byDroid), true, "initial listed snapshot must be bot-only");
  await Promise.resolve().then(() => {
    liveNodes[0].comments.nodes.push({
      databaseId: 21, body: "Please keep this open while we discuss.", url: "https://github.com/o/r/pull/7#discussion_r21",
      author: humanAuthor,
    });
  });
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: listedRaceThread, head, reply: true,
  });
  assert.equal(listedRaceThread.resolved, false, "live refresh must prevent auto-resolving a late maintainer reply");
  assert.equal(replies, 0, "live refresh must prevent posting fixed reply on a late maintainer reply");
  assert.equal(resolves, 0, "live refresh must prevent calling resolveReviewThread on a late maintainer reply");

  // 7d. Incomplete or failing refresh readback fails closed without mutating
  liveNodes = [{
    id: "T_fail", isResolved: false, path: "src/a.ts", line: 3,
    comments: {
      nodes: [{ databaseId: 22, body: markerBody, url: "https://github.com/o/r/pull/7#discussion_r22", author: droidAuthor }],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  }];
  const [failReadThread] = await listThreadsFn({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
  });
  failThreadRead = true;
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: failReadThread, head, reply: true,
  });
  failThreadRead = false;
  assert.equal(failReadThread.resolved, false, "failed live refresh must fail closed");
  assert.equal(replies, 0, "failed live refresh must not reply");
  assert.equal(resolves, 0, "failed live refresh must not resolve");

  liveNodes[0].comments.pageInfo = { hasNextPage: true, endCursor: "CURSOR_1" };
  truncateCommentCursor = true;
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: failReadThread, head, reply: true,
  });
  truncateCommentCursor = false;
  assert.equal(failReadThread.resolved, false, "incomplete comment pagination during live refresh must fail closed");
  assert.equal(replies, 0, "incomplete pagination must not reply");
  assert.equal(resolves, 0, "incomplete pagination must not resolve");

  // 7e. Bot-only listed snapshot and bot-only live refresh still auto-resolves
  liveNodes = [{
    id: "T_bot", isResolved: false, path: "src/a.ts", line: 3,
    comments: {
      nodes: [{ databaseId: 25, body: markerBody, url: "https://github.com/o/r/pull/7#discussion_r25", author: droidAuthor }],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  }];
  const [botThread] = await listThreadsFn({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
  });
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: botThread, head, reply: true,
  });
  assert.equal(botThread.resolved, true, "auto-resolve must still resolve bot-only threads");
  assert.equal(replies, 1, "auto-resolve should post fixed reply on bot-only thread");
  assert.equal(resolves, 1, "auto-resolve should call resolveReviewThread on bot-only thread");

  // 7f. Explicit manual resolve without head remains allowed
  const explicitThread = {
    nodeId: "T_explicit", commentId: 30, resolved: false,
    comments: [
      { id: 30, body: markerBody, byDroid: true },
      { id: 31, body: "Human note", byDroid: false },
    ],
  };
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: explicitThread,
  });
  assert.equal(explicitThread.resolved, true, "explicit manual resolve without head remains allowed");
  assert.equal(resolves, 2, "explicit manual resolve should call resolveReviewThread");
}
console.log("pinned action: base-bound securityReviewedBase, strict pulls.get, unpatched-writer guard, trusted SECURITY_REVIEW_ENABLED, and human-reply auto-resolve protection regressions passed");
