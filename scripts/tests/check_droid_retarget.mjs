import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import { resolve } from "node:path";
import vm from "node:vm";

const root = resolve(process.argv[2]);
function load(relative, name, scope) {
  const source = stripTypeScriptTypes(readFileSync(`${root}/src/${relative}`, "utf8"));
  const match = source.match(new RegExp(`(?:export )?((?:async )?function ${name}\\s*\\([\\s\\S]*?^})`, "m"));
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
function loadLifecycle(env = {}, autoResolve = true) {
  return load("github/operations/review-lifecycle.ts", "prepareReviewLifecycle", {
    process: { env }, Date, console,
    validatedRunAttempt: () => "1",
    findReviewSummary: async () => ({ id: 1, body: JSON.stringify(currentState) }),
    decodeReviewState: JSON.parse,
    isManualReviewRequest: () => false,
    stripReviewSessionMarkers: value => value,
    reviewConfigFromEnvironment: () => ({ review_auto_resolve: autoResolve }),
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

// 7. resolveDroidThread refreshes only the target thread by node ID before replying and again before resolving,
// propagates transient refresh errors for retry, and preserves fixed-reply tracking across retries and reruns
{
  const droidAuthor = { __typename: "Bot", login: "factory-droid", databaseId: 138933559 };
  const humanAuthor = { __typename: "User", login: "maintainer", databaseId: 42 };
  const markerBody = `<!-- droid-finding:v1 {"id":"f-live","sev":"P1"} -->`;
  const fixedReply = (sha) => `✅ Fixed in ${sha.slice(0, 7)}.`;
  const viewerLoginFn = load("github/operations/review-lifecycle.ts", "viewerLogin", {});
  const trustedAuthorFn = load("github/operations/review-lifecycle.ts", "trustedAuthor", {
    process: { env: {} },
    DROID_APP_BOT_ID: 138933559,
  });
  const appendCommentsFn = load("github/operations/review-lifecycle.ts", "appendRemainingThreadComments", {
    Set,
  });
  const loadByIdFn = load("github/operations/review-lifecycle.ts", "loadDroidThreadById", {
    viewerLogin: viewerLoginFn,
    trustedAuthor: trustedAuthorFn,
    appendRemainingThreadComments: appendCommentsFn,
    process: { env: {} },
    DROID_APP_BOT_ID: 138933559,
  });
  const decodeFindingMarkerFn = (body) => {
    const m = /^<!--\s*droid-finding:v1\s+(\{[\s\S]*?\})\s*-->$/m.exec(body);
    if (!m) return null;
    try {
      const v = JSON.parse(m[1]);
      return v && typeof v.id === "string" && ["P0", "P1", "P2"].includes(String(v.sev)) ? v : null;
    } catch {
      return null;
    }
  };
  const resolveThread = load("github/operations/review-lifecycle.ts", "resolveDroidThread", {
    fixedReplyBody: fixedReply,
    loadDroidThreadById: loadByIdFn,
    decodeFindingMarker: decodeFindingMarkerFn,
  });

  let replies = 0;
  let resolves = 0;
  let prWideScans = 0;
  let byIdReads = 0;
  const threadsById = new Map();
  let failNextByIdReads = 0;
  let truncateCommentCursor = false;
  let onReplyCreate = null;
  let replyError = null;

  const resolveOctokit = {
    rest: {
      pulls: {
        createReplyForReviewComment: async (req) => {
          replies += 1;
          if (replyError) {
            const err = replyError;
            replyError = null;
            if (onReplyCreate) onReplyCreate(req);
            throw err;
          }
          const created = { databaseId: 900 + replies, body: req.body, author: droidAuthor };
          for (const node of threadsById.values()) {
            if (node.comments.nodes[0]?.databaseId === req.comment_id) {
              node.comments.nodes.push(created);
            }
          }
          if (onReplyCreate) onReplyCreate(req);
          return { data: { id: created.databaseId } };
        },
      },
    },
    graphql: async (query, input = {}) => {
      if (query.includes("DroidViewer")) return { viewer: { login: "factory-droid[bot]" } };
      if (query.includes("DroidReviewThreads")) {
        prWideScans += 1;
        throw new Error("resolveDroidThread must not run PR-wide DroidReviewThreads scans");
      }
      if (query.includes("DroidReviewThreadById")) {
        assert.ok(
          !query.includes("{ id isResolved"),
          "DroidReviewThreadById must not select unused id field",
        );
        byIdReads += 1;
        if (failNextByIdReads > 0) {
          failNextByIdReads -= 1;
          throw new Error("Transient GraphQL refresh unavailable");
        }
        return { node: threadsById.get(input.id) ?? null };
      }
      if (query.includes("DroidReviewThreadComments")) {
        if (input.id === "T_unrelated") {
          throw new Error("Unrelated thread extra page failed");
        }
        if (truncateCommentCursor) {
          return { node: { comments: { nodes: [], pageInfo: { hasNextPage: true, endCursor: null } } } };
        }
        return { node: { comments: { nodes: [], pageInfo: { hasNextPage: false, endCursor: null } } } };
      }
      resolves += 1;
      const target = threadsById.get(input.id);
      if (target) target.isResolved = true;
      return { resolveReviewThread: { thread: { id: input.id, isResolved: true } } };
    },
  };

  // 7a. Snapshot already contains a human reply -> neither refresh, reply, nor resolve
  const humanThread = {
    nodeId: "T_human", commentId: 10, findingId: "f-live", resolved: false,
    comments: [
      { id: 10, body: markerBody, byDroid: true },
      { id: 11, body: "Maintainer objection", byDroid: false },
    ],
  };
  let humanSkipped = false;
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: humanThread, head, reply: true,
    onSkipAutoResolve: () => { humanSkipped = true; },
  });
  assert.equal(humanSkipped, true, "declined human-participated thread must invoke onSkipAutoResolve");
  assert.equal(humanThread.resolved, false, "auto-resolve must not resolve a human-participated thread");
  assert.equal(byIdReads, 0, "human-participated snapshot should short-circuit before refresh");
  assert.equal(replies, 0, "auto-resolve must not reply on a human-participated thread");
  assert.equal(resolves, 0, "auto-resolve must not call resolveReviewThread on a human-participated thread");

  // 7b. Empty snapshot fails closed
  const emptyThread = { nodeId: "T_empty", commentId: 12, findingId: "f-live", resolved: false, comments: [] };
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: emptyThread, head, reply: true,
  });
  assert.equal(emptyThread.resolved, false, "auto-resolve must fail closed on empty thread comments");
  assert.equal(resolves, 0, "auto-resolve must not resolve empty thread comments");

  // 7c. Bot-only snapshot, then maintainer replies before resolution -> neither reply nor resolve
  threadsById.set("T_race_before", {
    id: "T_race_before", isResolved: false,
    comments: {
      nodes: [
        { databaseId: 20, body: markerBody, author: droidAuthor },
        { databaseId: 21, body: "Please keep this open while we discuss.", author: humanAuthor },
      ],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  });
  const raceBeforeThread = {
    nodeId: "T_race_before", commentId: 20, findingId: "f-live", resolved: false,
    comments: [{ id: 20, body: markerBody, byDroid: true }],
  };
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: raceBeforeThread, head, reply: true,
  });
  assert.equal(raceBeforeThread.resolved, false, "live refresh must prevent auto-resolving a late maintainer reply");
  assert.equal(replies, 0, "live refresh must prevent posting fixed reply on a late maintainer reply");
  assert.equal(resolves, 0, "live refresh must prevent calling resolveReviewThread on a late maintainer reply");

  // 7d. Maintainer replies DURING createReplyForReviewComment -> post-reply refresh blocks resolveReviewThread
  threadsById.set("T_race_mid_reply", {
    id: "T_race_mid_reply", isResolved: false,
    comments: {
      nodes: [{ databaseId: 22, body: markerBody, author: droidAuthor }],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  });
  const raceMidThread = {
    nodeId: "T_race_mid_reply", commentId: 22, findingId: "f-live", resolved: false,
    comments: [{ id: 22, body: markerBody, byDroid: true }],
  };
  onReplyCreate = () => {
    threadsById.get("T_race_mid_reply").comments.nodes.push({
      databaseId: 23, body: "Wait, do not resolve this thread!", author: humanAuthor,
    });
  };
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: raceMidThread, head, reply: true,
  });
  onReplyCreate = null;
  assert.equal(replies, 1, "reply was posted before the concurrent maintainer reply arrived");
  assert.equal(raceMidThread.resolved, false, "post-reply refresh must prevent resolving after concurrent maintainer reply");
  assert.equal(resolves, 0, "post-reply refresh must not call resolveReviewThread when maintainer replied during reply post");

  // 7e. Transient refresh failure throws (observable & retryable) and does NOT suppress the fixed reply on retry
  threadsById.set("T_retry_reply", {
    isResolved: false,
    comments: {
      nodes: [{ databaseId: 24, body: markerBody, author: droidAuthor }],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  });
  const retryThread = {
    nodeId: "T_retry_reply", commentId: 24, findingId: "f-live", resolved: false,
    comments: [{ id: 24, body: markerBody, byDroid: true }],
  };
  let replyState = "needed";
  let retrySkipped = false;
  failNextByIdReads = 1;
  await assert.rejects(
    resolveThread({
      octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
      thread: retryThread, head, reply: replyState === "needed", replyConfirmed: replyState === "confirmed",
      onReplyConfirmed: () => { replyState = "confirmed"; },
      onReplyAmbiguous: () => { if (replyState === "needed") replyState = "ambiguous"; },
      onSkipAutoResolve: () => { retrySkipped = true; },
    }),
    /Transient GraphQL refresh unavailable/,
    "transient refresh error must throw so optionalGitHubOperation can retry and warn",
  );
  assert.equal(retrySkipped, false, "transient refresh error must not invoke onSkipAutoResolve");
  assert.equal(replyState, "needed", "refresh failure before reply must keep replyState needed");
  assert.equal(retryThread.resolved, false, "failed refresh must not mark thread resolved");
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: retryThread, head, reply: replyState === "needed", replyConfirmed: replyState === "confirmed",
    onReplyConfirmed: () => { replyState = "confirmed"; },
    onReplyAmbiguous: () => { if (replyState === "needed") replyState = "ambiguous"; },
  });
  assert.equal(replyState, "confirmed", "successful reply must confirm replyState");
  assert.equal(retryThread.resolved, true, "retry after transient refresh failure must resolve bot-only thread");
  assert.equal(replies, 2, "retry must still post the fixed reply");
  assert.equal(resolves, 1, "retry must call resolveReviewThread once");

  // 7e2. Definite 4xx reply rejection keeps replyState needed and never resolves without a reply
  threadsById.set("T_reject_422", {
    isResolved: false,
    comments: {
      nodes: [{ databaseId: 240, body: markerBody, author: droidAuthor }],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  });
  const reject422Thread = {
    nodeId: "T_reject_422", commentId: 240, findingId: "f-live", resolved: false,
    comments: [{ id: 240, body: markerBody, byDroid: true }],
  };
  let reject422State = "needed";
  replyError = Object.assign(new Error("Validation failed"), { status: 422 });
  await assert.rejects(
    resolveThread({
      octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
      thread: reject422Thread, head, reply: reject422State === "needed", replyConfirmed: false,
      onReplyConfirmed: () => { reject422State = "confirmed"; },
      onReplyAmbiguous: () => { if (reject422State === "needed") reject422State = "ambiguous"; },
    }),
    /Validation failed/,
  );
  assert.equal(reject422State, "needed", "4xx rejection must keep replyState needed");
  assert.equal(reject422Thread.resolved, false, "4xx rejection must not resolve thread");
  assert.equal(resolves, 1, "4xx rejection must not call resolveReviewThread");

  // 7e3. Ambiguous 500 without landed reply neither duplicates POST nor resolves; confirmed landed reply resolves without duplicate POST
  threadsById.set("T_ambig_unconfirmed", {
    isResolved: false,
    comments: {
      nodes: [{ databaseId: 241, body: markerBody, author: droidAuthor }],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  });
  const ambigUnconfirmed = {
    nodeId: "T_ambig_unconfirmed", commentId: 241, findingId: "f-live", resolved: false,
    comments: [{ id: 241, body: markerBody, byDroid: true }],
  };
  let ambigState = "needed";
  const repliesBeforeAmbig = replies;
  replyError = Object.assign(new Error("Upstream 500"), { status: 500 });
  await assert.rejects(
    resolveThread({
      octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
      thread: ambigUnconfirmed, head, reply: ambigState === "needed", replyConfirmed: false,
      onReplyConfirmed: () => { ambigState = "confirmed"; },
      onReplyAmbiguous: () => { if (ambigState === "needed") ambigState = "ambiguous"; },
    }),
    /Upstream 500/,
  );
  assert.equal(ambigState, "ambiguous", "500 error must record ambiguous replyState");
  let ambigSkipped = false;
  await assert.rejects(
    resolveThread({
      octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
      thread: ambigUnconfirmed, head, reply: ambigState === "needed", replyConfirmed: false,
      onReplyConfirmed: () => { ambigState = "confirmed"; },
      onReplyAmbiguous: () => { if (ambigState === "needed") ambigState = "ambiguous"; },
      onSkipAutoResolve: () => { ambigSkipped = true; },
    }),
    /not confirmed on GitHub/,
    "unconfirmed ambiguous reply must surface an error for retries/warnings rather than silently returning",
  );
  assert.equal(ambigSkipped, false, "unconfirmed ambiguous reply must not invoke onSkipAutoResolve");
  assert.equal(replies - repliesBeforeAmbig, 1, "ambiguous retry must not duplicate POST");
  assert.equal(ambigUnconfirmed.resolved, false, "unconfirmed ambiguous reply must not resolve without fixed reply");
  assert.equal(resolves, 1, "unconfirmed ambiguous reply must not call resolveReviewThread");
  threadsById.get("T_ambig_unconfirmed").comments.nodes.push({
    databaseId: 242, body: `✅ Fixed in ${head.slice(0, 7)}.`, author: droidAuthor,
  });
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: ambigUnconfirmed, head, reply: ambigState === "needed", replyConfirmed: false,
    onReplyConfirmed: () => { ambigState = "confirmed"; },
    onReplyAmbiguous: () => { if (ambigState === "needed") ambigState = "ambiguous"; },
  });
  assert.equal(ambigState, "confirmed", "live refresh observing fixed reply must confirm replyState");
  assert.equal(replies - repliesBeforeAmbig, 1, "confirmed ambiguous retry must not duplicate POST");
  assert.equal(ambigUnconfirmed.resolved, true, "confirmed reply must allow resolution");
  assert.equal(resolves, 2, "confirmed reply must resolve once");

  // 7e4. Already-confirmed reply from a prior run resolves on stale GraphQL read without duplicating POST
  threadsById.set("T_confirmed_stale", {
    isResolved: false,
    comments: {
      nodes: [{ databaseId: 243, body: markerBody, author: droidAuthor }],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  });
  const confirmedStale = {
    nodeId: "T_confirmed_stale", commentId: 243, findingId: "f-live", resolved: false,
    comments: [{ id: 243, body: markerBody, byDroid: true }],
  };
  const repliesBeforeStale = replies;
  await resolveThread({
    octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
    thread: confirmedStale, head, reply: false, replyConfirmed: true,
  });
  assert.equal(replies - repliesBeforeStale, 0, "confirmed prior reply must not duplicate POST on stale read");
  assert.equal(confirmedStale.resolved, true, "confirmed prior reply must resolve natively");
  assert.equal(resolves, 3, "confirmed prior reply must call resolveReviewThread once");

  // 7f. Incomplete pagination throws instead of silently succeeding
  threadsById.set("T_trunc", {
    id: "T_trunc", isResolved: false,
    comments: {
      nodes: [{ databaseId: 26, body: markerBody, author: droidAuthor }],
      pageInfo: { hasNextPage: true, endCursor: "CURSOR_1" },
    },
  });
  const truncThread = {
    nodeId: "T_trunc", commentId: 26, findingId: "f-live", resolved: false,
    comments: [{ id: 26, body: markerBody, byDroid: true }],
  };
  truncateCommentCursor = true;
  await assert.rejects(
    resolveThread({
      octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
      thread: truncThread, head, reply: true,
    }),
    /review-comment page cursor/,
    "incomplete pagination cursor must throw rather than silently stranding thread",
  );
  truncateCommentCursor = false;
  assert.equal(truncThread.resolved, false, "incomplete pagination must not resolve thread");

  // 7g. Two fixed targets succeed via target-only node queries even when an unrelated paginated thread would fail
  threadsById.set("T_unrelated", {
    id: "T_unrelated", isResolved: false,
    comments: {
      nodes: [{ databaseId: 27, body: markerBody, author: droidAuthor }],
      pageInfo: { hasNextPage: true, endCursor: "BAD_UNRELATED" },
    },
  });
  threadsById.set("T_target_1", {
    id: "T_target_1", isResolved: false,
    comments: {
      nodes: [{ databaseId: 28, body: markerBody, author: droidAuthor }],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  });
  threadsById.set("T_target_2", {
    id: "T_target_2", isResolved: false,
    comments: {
      nodes: [{ databaseId: 29, body: markerBody, author: droidAuthor }],
      pageInfo: { hasNextPage: false, endCursor: null },
    },
  });
  const target1 = { nodeId: "T_target_1", commentId: 28, findingId: "f-live", resolved: false, comments: [{ id: 28, body: markerBody, byDroid: true }] };
  const target2 = { nodeId: "T_target_2", commentId: 29, findingId: "f-live", resolved: false, comments: [{ id: 29, body: markerBody, byDroid: true }] };
  const byIdBeforeTargets = byIdReads;
  await resolveThread({ octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7, thread: target1, head, reply: true });
  await resolveThread({ octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7, thread: target2, head, reply: true });
  assert.equal(target1.resolved, true, "first fixed target must resolve despite unrelated thread failure");
  assert.equal(target2.resolved, true, "second fixed target must resolve despite unrelated thread failure");
  assert.equal(prWideScans, 0, "resolveDroidThread must never perform PR-wide DroidReviewThreads scans");
  assert.equal(byIdReads - byIdBeforeTargets, 4, "each replied target performs exactly pre-reply and post-reply node reads");

  // 7g2. Live root marker removal, substitution, or comment-ID mismatch blocks reply and resolution
  const otherMarkerBody = `<!-- droid-finding:v1 {"id":"f-other","sev":"P1"} -->`;
  for (const [label, liveNodes, postReplyMutate] of [
    ["pre-reply root marker removed", [{ databaseId: 30, body: "Edited comment without marker", author: droidAuthor }], null],
    ["pre-reply root marker substituted", [{ databaseId: 30, body: otherMarkerBody, author: droidAuthor }], null],
    ["pre-reply root comment ID mismatch", [{ databaseId: 300, body: markerBody, author: droidAuthor }], null],
    [
      "post-reply root marker removed",
      [{ databaseId: 30, body: markerBody, author: droidAuthor }],
      (node) => { node.comments.nodes[0].body = "Marker stripped after reply"; },
    ],
    [
      "post-reply root marker substituted",
      [{ databaseId: 30, body: markerBody, author: droidAuthor }],
      (node) => { node.comments.nodes[0].body = otherMarkerBody; },
    ],
  ]) {
    const id = `T_root_${label.replace(/[^a-z0-9]+/g, "_")}`;
    threadsById.set(id, {
      id, isResolved: false,
      comments: {
        nodes: liveNodes.map((n) => ({ ...n })),
        pageInfo: { hasNextPage: false, endCursor: null },
      },
    });
    const t = {
      nodeId: id, commentId: 30, findingId: "f-live", resolved: false,
      comments: [{ id: 30, body: markerBody, byDroid: true }],
    };
    const repliesBefore = replies;
    const resolvesBefore = resolves;
    onReplyCreate = postReplyMutate ? () => postReplyMutate(threadsById.get(id)) : null;
    await resolveThread({
      octokit: resolveOctokit, owner: "owner", repo: "repo", prNumber: 7,
      thread: t, head, reply: true,
    });
    onReplyCreate = null;
    assert.equal(t.resolved, false, `${label}: must not resolve thread`);
    assert.equal(resolves, resolvesBefore, `${label}: must not call resolveReviewThread`);
    if (!postReplyMutate) {
      assert.equal(replies, repliesBefore, `${label}: must not post fixed reply`);
    }
  }

  // 7h. Patched github-post-review.ts narrows fixedIn and persists fixedReplyState across runs
  const postReviewSource = readFileSync(`${root}/src/entrypoints/github-post-review.ts`, "utf8");
  assert.ok(
    postReviewSource.includes("const fixedIn = finding.fixedIn;") && postReviewSource.includes("if (!fixedIn) continue;"),
    "github-post-review.ts must narrow finding.fixedIn for strict TypeScript checking",
  );
  assert.ok(
    postReviewSource.includes("onReplyConfirmed: () => {") && postReviewSource.includes("onReplyAmbiguous: () => {"),
    "github-post-review.ts must track confirmed and ambiguous fixed-reply states separately",
  );
  assert.ok(
    postReviewSource.includes("finding.fixedReplyState = replyState;") &&
      postReviewSource.includes('replyState === "confirmed" ? "confirmed" : undefined'),
    "github-post-review.ts must persist confirmed fixedReplyState even after successful resolution",
  );
  const markersSource = readFileSync(`${root}/src/core/review/markers/index.ts`, "utf8");
  assert.ok(
    markersSource.includes('finding.fixedReplyState === "needed"') &&
      markersSource.includes('finding.fixedReplyState === "ambiguous"') &&
      markersSource.includes('finding.fixedReplyState === "confirmed"'),
    "markers/index.ts must preserve needed/ambiguous/confirmed fixedReplyState in compact closed finding serialization",
  );

  // 7h2. Ordinary same-head rerun does not skip when thread-backed pending thread work remains,
  // and resumes skipping once resolved with confirmed fixedReplyState.
  for (const [label, findingState, expectSkip] of [
    [
      "pending resolve on thread-backed finding",
      [{
        id: "f-pending", sev: "P2", state: "resolved", threadId: "T_1", commentId: 10,
        finding: { id: "f-pending", state: "resolved", fixedIn: head, pendingThreadAction: "resolve", fixedReplyState: "needed" },
      }],
      false,
    ],
    [
      "resolved thread-backed finding with fixedIn and needed reply state",
      [{
        id: "f-reply", sev: "P2", state: "resolved", threadId: "T_1", commentId: 10,
        finding: { id: "f-reply", state: "resolved", fixedIn: head, fixedReplyState: "needed" },
      }],
      false,
    ],
    [
      "resolved thread-backed finding with pending resolve and ambiguous reply state skips automatic full rerun",
      [{
        id: "f-ambig", sev: "P2", state: "resolved", threadId: "T_1", commentId: 10,
        finding: { id: "f-ambig", state: "resolved", fixedIn: head, pendingThreadAction: "resolve", fixedReplyState: "ambiguous" },
      }],
      true,
    ],
    [
      "reopened thread-backed finding with abandoned needed reply state",
      [{
        id: "f-reopened", sev: "P2", state: "open", threadId: "T_1", commentId: 10,
        finding: { id: "f-reopened", state: "open", fixedReplyState: "needed" },
      }],
      true,
    ],
    [
      "reopened thread-backed finding with abandoned ambiguous reply state",
      [{
        id: "f-reopened-ambig", sev: "P2", state: "open", threadId: "T_1", commentId: 10,
        finding: { id: "f-reopened-ambig", state: "open", fixedReplyState: "ambiguous" },
      }],
      true,
    ],
    [
      "resolved thread-backed finding with confirmed receipt and no pending action",
      [{
        id: "f-done", sev: "P2", state: "resolved", threadId: "T_1", commentId: 10,
        finding: { id: "f-done", state: "resolved", fixedIn: head, fixedReplyState: "confirmed" },
      }],
      true,
    ],
  ]) {
    currentState = {
      head, base, securityReviewedHead: head, securityReviewedBase: base,
      diffHash: "same", findings: findingState,
    };
    liveBase = base;
    const rerunCtx = {
      repository: { owner: "owner", repo: "repo" },
      entityNumber: 7, runId: "9", eventAction: "synchronize",
      payload: { pull_request: { base: { sha: base } } },
      inputs: { reviewConfig: { review_incremental: true, review_summary: "off", review_max_auto_runs: 0 } },
    };
    const rerunRes = await lifecycle({ context: rerunCtx, octokit, headSha: head, baseSha: base });
    const rerunSkip = identical({
      full: rerunRes.run.full, incrementalUsed: false,
      empty: false, hash: "same", previousHash: "same", previousHead: head,
    });
    if (expectSkip) {
      assert.match(rerunRes.skipReason, /No new changes/, `${label}: expected same-head skip`);
      assert.match(rerunSkip, /No new changes/, `${label}: expected identical-diff skip`);
    } else {
      assert.equal(rerunRes.skipReason, undefined, `${label}: ordinary same-head rerun must not skip pending thread work`);
      assert.equal(rerunSkip, undefined, `${label}: identical diff must not skip pending thread work`);
      assert.equal(rerunRes.run.full, true, `${label}: run.full must be true while thread work is pending`);
    }
  }

  // 7i. Explicit manual resolve without head remains allowed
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

  // 7j. Disabled review_auto_resolve skips resolve/fixedReplyState reruns while keeping reopen
  const noAutoLifecycle = loadLifecycle({ SECURITY_REVIEW_ENABLED: "false" }, false);
  for (const [label, findingItem, expectSkip] of [
    [
      "auto_resolve=false ignores pending resolve",
      { id: "f-r", state: "open", threadId: "T1", finding: { pendingThreadAction: "resolve" } },
      true,
    ],
    [
      "auto_resolve=false ignores ambiguous fixedReplyState",
      { id: "f-a", state: "resolved", threadId: "T2", finding: { fixedIn: head, fixedReplyState: "ambiguous" } },
      true,
    ],
    [
      "auto_resolve=false still runs pending reopen",
      { id: "f-o", state: "open", threadId: "T3", finding: { pendingThreadAction: "reopen" } },
      false,
    ],
  ]) {
    currentState = { head, base, securityReviewedHead: head, securityReviewedBase: base, diffHash: "same", findings: [findingItem] };
    const ctx = {
      repository: { owner: "owner", repo: "repo" },
      entityNumber: 7, runId: "2", eventAction: "synchronize",
      payload: { pull_request: { base: { sha: base } } },
      inputs: { reviewConfig: { review_incremental: true, review_summary: "off", review_max_auto_runs: 0 } },
    };
    const res = await noAutoLifecycle({ context: ctx, octokit, headSha: head, baseSha: base });
    if (expectSkip) {
      assert.match(res.skipReason, /No new changes/, `${label}: expected same-head skip`);
    } else {
      assert.equal(res.skipReason, undefined, `${label}: reopen must not skip`);
      assert.equal(res.run.full, true, `${label}: run.full must be true for reopen`);
    }
  }

  // 7k. Viewer lookup failure propagates for viewer-authenticated roots; trustedViewer avoids redundant lookups
  const viewerBotAuthor = { __typename: "Bot", login: "custom-droid", databaseId: 999999 };
  let viewerCalls = 0;
  let failViewer = true;
  const viewerOctokit = {
    graphql: async (query) => {
      if (query.includes("DroidViewer")) {
        viewerCalls += 1;
        if (failViewer) throw new Error("Transient viewer lookup failed");
        return { viewer: { login: "custom-droid[bot]" } };
      }
      if (query.includes("DroidReviewThreadById")) {
        return {
          node: {
            isResolved: false,
            comments: {
              nodes: [{ databaseId: 77, body: markerBody, author: viewerBotAuthor }],
              pageInfo: { hasNextPage: false, endCursor: null },
            },
          },
        };
      }
      return { resolveReviewThread: { thread: { id: "T_v", isResolved: true } } };
    },
  };
  await assert.rejects(
    loadByIdFn({ octokit: viewerOctokit, threadId: "T_v" }),
    /Transient viewer lookup failed/,
    "viewer lookup failure must propagate when comment author relies on viewer identity",
  );
  const viewerCallsBeforeReuse = viewerCalls;
  const reused = await loadByIdFn({ octokit: viewerOctokit, threadId: "T_v", viewer: "custom-droid[bot]" });
  assert.equal(viewerCalls, viewerCallsBeforeReuse, "trustedViewer must skip redundant DroidViewer query");
  assert.equal(reused?.comments[0]?.byDroid, true, "reused viewer must authenticate viewer-bot root");
  failViewer = false;

  // 7l. Thread-comment pagination query appears once (shared appendRemainingThreadComments helper)
  const lifecycleSrc = readFileSync(`${root}/src/github/operations/review-lifecycle.ts`, "utf8");
  assert.equal(
    lifecycleSrc.split("query DroidReviewThreadComments(").length - 1,
    1,
    "DroidReviewThreadComments query must be defined in one shared helper",
  );
  assert.equal(
    lifecycleSrc.split("appendRemainingThreadComments({").length - 1,
    2,
    "both listDroidThreads and loadDroidThreadById must share appendRemainingThreadComments",
  );
}
console.log("pinned action: base-bound securityReviewedBase, strict pulls.get, unpatched-writer guard, trusted SECURITY_REVIEW_ENABLED, and human-reply auto-resolve protection regressions passed");
