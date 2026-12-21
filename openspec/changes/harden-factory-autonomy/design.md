## Context

See `proposal.md` for motivation and scope. At proposal time, execution was:

```text
feature-pipeline.yml
  board-intake: sync labels -> start issue
  droid-pipeline: one droid exec --auto high
    agent performs stages, scores itself, archives, marks work-item done
    agent opens Draft PR; maintainer must merge
```

`scripts/feature-pipeline` has mechanical guards and 16 passing offline tests,
but only argument/key failures exercise `scripts/run-droid-pipeline`. Its done
guard checks strict specs, not remote delivery. Project synchronization is
best-effort and score values above one currently pass.

The repository requires the complete gate, protected PR delivery, configured Git
identity, no dependency approval bypass, and no environment repair installs.
The local preflight and four living specs pass. The configured Factory key has
produced an actual code/security summary on test PR #40; that reviewer could not
pull the pinned build image and did not run tests. An unrelated factory run was
already executing during this audit; this change does not interfere with it.
The review log also records HTTP 403 on `POST /check-runs`; the current review
workflow grants neither `checks: write` nor `packages: read`.

Main requires an up-to-date `gate` check and resolved review threads. Its queued
auto-merge setting is disabled, so the controller will use an exact-head
immediate protected merge rather than enabling a repository setting.

## Goals / Non-Goals

**Goals**

- Make stage completion depend on controller-verified evidence.
- Deliver authorized issues through protected PRs without a manual merge.
- Recover the same work identity after repeated events, failures, or partial
  remote writes; expose missing prerequisites before expensive worker runs.
- Preserve the current CLI entry points and test injection seams.

**Non-Goals**

- A general Open Factory Spec interpreter or generic YAML/schema engine.
- Automatic work selection, new tickets, or silent dependency/tool installation.
- Changing application crates, weakening checks, or modifying forge settings.

## Decisions

### 1. Separate the controller from workers

Keep `scripts/run-droid-pipeline` as the public entry point. Move orchestration
into focused controller helpers using existing Bash and Python standard-library
tools; use jq for JSON checks in shell and CI. The controller owns forge calls,
stage labels, checkpoint writes, validation, and merging. Worker prompts contain
only their current stage contract and required context.

Workers run in disposable checkouts in the existing capability-free container,
with a fresh HOME and without the controller's forge token, GitHub credential
configuration, or Docker socket. Mount the verified Droid binary read-only and
grant only the inference credentials/network access required for the worker.
Build/gate execution retains the repository's offline container path. If this
runner cannot execute the pinned binary, readiness blocks; it does not install
tools into the image.

Inference is brokered per run (#78): the controller starts a capability-free
broker container (Python standard library + OpenSSL from the pinned
`rust-devcontainer` image, keeping `ca.key` confined to container tmpfs) that
alone holds the upstream `FACTORY_API_KEY`, attached to a per-run Docker
`--internal` bridge with `com.docker.network.bridge.inhibit_ipv4=true` (no host
bridge IPv4 gateway) and upstream egress. The broker binds its listener strictly
to its internal worker-facing alias, enforces a short pre-authentication timeout
and bounded connection slots, rejects `CONNECT` to non-allowlisted hosts,
rejects unsupported HTTP `Upgrade` requests (`501`), handles `Expect: 100-continue`,
caps aggregate fixed-length and chunked request bodies, and requires the verified
per-run session token before dialing or writing upstream. A persistent upstream
connection that closes while idle is retired before the next request is read and
re-dialed lazily, so a worker request is never written into a dead connection and
no already-written request bytes are ever replayed. The broker entry point takes
its bind alias, port, and readiness marker from controller-provided settings only.
Readiness skips the topology probe entirely when the trusted-image pin check
blocked, and host-address discovery honors the run budget and cancellation.
Workers join only the
host-isolated internal network (no direct external or host-service egress),
receive `HTTPS_PROXY`/`HTTP_PROXY`, the public ephemeral CA
(`NODE_EXTRA_CA_CERTS`/`SSL_CERT_FILE`), and the disposable session token
instead of the upstream key. Readiness verifies the internal network policy,
denial of a benign host-side TCP listener, broker egress policy, and key
isolation without performing a model request. A broker that cannot start or
verify fails closed; no direct-key fallback exists.

Trusted host-side validation must not resolve Python imports from a candidate
working directory. Worker artifacts are path/type/size checked before host reads,
and authoritative gate evidence uses an isolated snapshot of the verified
commit with the pinned image and required coverage floor. Controller hook
reports remain outside candidate-writable mounts.

The current single privileged agent was rejected because a successful exit and
an issue instruction can otherwise stand in for controller-owned decisions.
Autonomy flags or environment scrubbing alone are not a security boundary.

### 2. Use the manifest's bounded execution contract

`factory/factory.yaml` remains the declarative repository, runner, stage, and
board contract. A small checked reader supports the literal subset this factory
actually uses and rejects unsupported forms, duplicate required fields, missing
references, and paths outside `factory/`. It is not a general YAML parser.

Readiness cross-checks the declared stage/board mapping, existing workers and
scorers, and runner image against the pinned environment. Runtime-specific
delivery mode and budgets live in `factory/runtime-policy.json`, with one
versioned JSON contract rather than duplicated prompt defaults.

The image has Python but no `yaml` module. Adding a parser or applying the
upstream schema at main was rejected: that schema now targets `0.2.0`, whereas
this factory declares `0.1` and has a custom board mapping. Keep the version and
report the bounded validation scope honestly.

### 3. Persist identity and verified checkpoints

State includes repository, issue, actor authority, slug, work-item ID, base/head
SHAs, deterministic branch, delivery/finalization PR identifiers, stage,
attempts, evidence references, blocker, and checkpoint revision. Store it under
an ignored private `.reports/factory/` directory and upsert one marked issue
checkpoint comment. Never store keys, full issue payloads, or raw prompts.

The same issue always reuses its identity. Remote PR/head/merge readback is
authoritative after restart; restored JSON is validated and cannot manufacture
completed gates. An issue lock and repository admission lock propagate through
controller children; one repository-wide CI concurrency key covers manual and issue-label
events across issues so hosted WIP=1 admission cannot race across runners. WIP=1 admission requires audited closeout of other staged work.

Push only verified checkpoint commits through normal hooks. On hosted runner
loss, unpublished partial implementation may be retried from the last verified
remote checkpoint. Local partial work stays in its isolated checkout. Recovery
preserves work identity, not a promise that every uncommitted edit survives.

### 4. Verify every stage and bound its execution

```text
authorized admission
  preflight + readiness + board readback
  triage -> verified scope/identity
  spec -> complete artifacts + factory-intake
  implement -> committed diff + exact-tip full gate
  score -> independent reviewer contexts + validated JSON
  handoff -> protected implementation PR -> protected metadata PR
  done -> main readback + strict specs + close issue
```

Validate worker outputs as strict JSON with the expected identity/head and
required files. Independent scorer processes return verdict, score, evidence,
and findings; reject nonfinite/out-of-range scores, missing approve verdicts, or
stale heads. Existing numeric CLI flags cannot substitute for controller-owned
scorer evidence in autonomous delivery.

Initial policy defaults: three revision attempts, three main-refresh attempts,
ten minutes per external-check wait, and a 58-minute controller deadline. The
hosted job allows 80 minutes including setup. The controller deadline dominates
per-operation budgets.
Timeout and signal handlers stop and reap only owned child processes. Blocker
publication failure remains a nonzero, unverified mutation requiring recovery.

### 5. Deliver through two protected PRs

The implementation PR is non-draft, references the issue without closing it,
contains archived capability specs, and leaves its work-item at handoff.
Automatic Droid review must run on opened, reopened, ready-for-review, and
synchronize events, plus edited events for base retargeting.

Before merging, verify local exact-tip full-gate evidence, successful required
CI checks, both scorer records, resolved findings, and a trusted Droid
completion summary identifying the current head and review run with code and
security results. Bind the run to the PR number, base ref, and base SHA; a review
of another base is not evidence for the current diff. The observed author may be
`github-actions[bot]`; do not require a formal approval review or a separate check creation that the action
cannot always confirm.
Give that workflow the minimal check/package permissions, authenticated GHCR
access, and an explicit container preflight so these observed failures are not
hidden by a successful review summary. A standalone check still does not replace
the current-head published code/security result.

Deliver each verified PR head through a locally built two-parent merge commit
(exact verified head tree on top of the verified `origin/main` base SHA) pushed
to `refs/heads/main` only with `--force-with-lease=refs/heads/main:<verified_base>`
over a strict fast-forward descendant of `verified_base`. Because GitHub's PR
merge API pins only the head SHA and cannot prevent a concurrent retarget race,
and a bare fast-forward push accepts an advanced `main` already in `HEAD`,
pinning `verified_base` as the expected old OID enforces exact compare-and-swap
against `refs/heads/main` without ever rewriting history.

Online readiness verifies protection and atomic-destination permission from one
shared paginated snapshot of `rules/branches/main`, without requiring unused
squash merge settings. It inspects every active ruleset restricting a two-parent
ref update (including `pull_request`, `required_linear_history`, and
`required_status_checks`) under the user-token actor contract and classic
`branchProtectionRules` (including `lockBranch` and `pushAllowances`), and
fails closed when `required_signatures` or classic `requiresCommitSignatures`
cannot be satisfied by unsigned local merge commits. Before pushing, the
controller enforces every PR requirement itself, including current-head CI,
resolved threads, `main`-bound Droid code/security review for the exact base SHA,
and every required PR approval (human count, Code Owners, last-push approval,
and required reviewers); it never bypasses required checks, reviews, approvals,
or commit-signature requirements and never rewrites history.

If `main` moves during waits, preparation, or push (including server-side stale
ref rejections), the controller integrates `origin/main` in the isolated feature
branch, reruns validation and review, and retries within the bounded budget.
Controller cancellation and total-budget exhaustion propagate promptly during
merged readback. Already merged PRs remain recoverable through exact-head,
main-target, and merge-ancestry readback. Recovery and terminal verification
share the same complete PR-ownership check; metadata recovery compares exact
blob bytes and tree-entry mode rather than normalized text.

After merge readback, create or reuse a metadata-only PR from current main to
mark the work-item done. Validate and review that PR under the same protected
atomic delivery rules. Only its verified merge permits stage:done and issue
closure. This second PR costs another gate/review cycle, but avoids unreviewed
metadata changes or premature done state. If it stalls, report "code merged;
finalization pending" and recover it without reimplementing the feature.

### 6. Validate credentials before admission mutations

Share the maintainer-authority check between board admission and worker launch.
Validate the effective forge token for the repository, PR workflow initiation,
and configured Project #4 access. A token that suppresses required downstream
CI is not an acceptable fallback for autonomous delivery.

Readiness checks secret metadata only. Factory-key validity is an explicit,
read-only, separately authorized smoke request; default readiness never spends
model credits. Installed ticket/dispatch launchers remain the only intake path
for newly authorized work and same-issue recovery.

### 7. Make readiness evidence inspectable

Add `scripts/factory-readiness` with offline and online modes, human and JSON
output, explicit check identifiers, passed/blocked/not-run states, evidence,
and remediation. Online mode only reads remote state. Distinguish config,
credentials, executed reviews, and end-to-end delivery evidence.

Keep one durable per-run result with base/head, stage durations, attempt counts,
gate/scorer/review/merge links, and blockers. Emit a sanitized CI summary and
retain safe diagnostic artifacts on failure. Do not present these checks as a
new global 84-criterion Factory readiness score.

### 8. Report and explicitly clean orphaned per-run cache volumes

A run killed before its owned-resource cleanup (for example, an outer command
timeout) can leave `crust-factory-cargo-<run>` / `crust-factory-target-<run>`
volumes behind; their stale Compose labels then warn on every later container
launch. Readiness therefore reports `orphaned-volumes`: a volume matches the
per-run factory naming pattern and no container references it. The check is
not-run without a validated manifest so an untrusted tree never triggers
Docker calls. Removal is never automatic or broad: the explicit
`scripts/factory-volumes cleanup [--owner <run>] [VOLUME ...]` command
re-verifies local-only usage at removal time, excludes Swarm cluster volumes,
removes matching volumes one by one without `--force` so Docker retains its
in-use protection and partial failures report both confirmed deletions and
failed volumes, and stops its active Docker child on `SIGTERM`. To protect live
runs across the fetch-to-gate interval in `scripts/in-container`, owner-scoped
`fetch` runs retain an owner-labeled container reference on `cargo-home` until
the follow-up container finishes.

## Risks / Trade-offs

- [Worker sandbox cannot run Droid] -> smoke the exact binary in the pinned
  image before implementation; report a runner blocker without repairing it.
- [Forge tokens or image access differ by job] -> check each effective
  controller/reviewer environment, not only host preflight or secret presence.
- [Model claims success or invents scores] -> verify artifacts and exact-head
  structured results, use independent scorer contexts, and retain evidence.
- [Partial forge writes] -> checkpoint revision plus remote readback and
  idempotent upserts; never claim mutation success from a suppressed error.
- [Two PRs exceed the run deadline] -> leave explicit finalization state and
  resume the same metadata PR in another authorized execution.
- [Manifest syntax evolves] -> bounded reader rejects unsupported changes;
  generic schema/version adoption requires a separate dependency/version choice.
- [Existing callers use weak done semantics] -> document the breaking guard
  and required delivery evidence while preserving CLI shapes.

## Migration Plan

1. Add readiness/controller checks and offline fakes before changing delivery.
2. Align manifest, stage/worker contracts, runner wiring, and workflow triggers.
3. Preserve current entry points; introduce the stricter done guard with a
   documented recovery path for existing handoff/draft work.
4. Run the full repository gate and strict OpenSpec validators on the final
   implementation, with repeated process/concurrency tests.
5. Use an explicitly authorized disposable work-item for live acceptance;
   verify real code/security review, protected delivery, metadata finalization,
   issue closure, and cleanup. Do not dispatch arbitrary backlog issues.
6. Rollback uses a normal reviewed revert. Preserve open PRs and checkpoints;
   stop automatic delivery explicitly rather than deleting partially delivered
   work or rewriting published history.
