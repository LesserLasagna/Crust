# Factory operations

The factory executes only an explicitly authorized open issue. Maintainer
authority is checked for both label events and manual dispatch. The controller
owns admission, evidence, and delivery; workers receive untrusted issue
requirements in disposable containers without forge credentials or a Docker socket.

## Prerequisites

The hosted workflow requires repository secrets `FACTORY_API_KEY` for inference
and `PIPELINE_GH_TOKEN` for repository writes, Project #4 access, and downstream
PR workflows. `GITHUB_TOKEN` is not a delivery fallback because its writes
suppress those workflows. Secret presence does not prove a valid inference key
or successful delivery. Default readiness spends no model credits.

Worker inference is isolated through a per-run HTTPS CONNECT broker on a
per-run Docker `--internal` network: only the broker container holds the
upstream `FACTORY_API_KEY`, workers receive a disposable session token and an
ephemeral public CA, and non-allowlisted egress is refused. Readiness verifies
this topology in `worker-inference-isolation` without a model request. See
[the factory overview](../factory/README.md#controller-execution-and-recovery).

Repository variables `FACTORY_GIT_NAME` and `FACTORY_GIT_EMAIL` supply the
maintainer-approved identity on a fresh hosted runner. Existing identity is
preserved. Local execution requires its own configured author and committer;
missing identity is an environment configuration failure, not permission to
invent an author.

Use the pinned environment with its existing tools and cache:

```sh
scripts/in-container just preflight
scripts/factory-readiness --offline
scripts/factory-readiness --online --json
```

Online readiness reads forge configuration and evidence without mutation. The
hosted job runs it before the first label or board write, so a token without
Project #4 update permission or the required scopes fails before any change.
Passed configuration checks do not establish live end-to-end acceptance.
Missing tools, credentials, dependency approval, or access block execution;
they do not authorize environment repairs or policy changes.

### Cache volume hygiene and board audits

*Blocker remediation*: offline readiness blocks on `orphaned-volumes` when an
interrupted run leaves unused local per-run factory cache volumes behind. Run
the exact-name command printed by readiness
(`scripts/factory-volumes cleanup <volume...>`) so caches created after
inspection are not deleted.

*Host-wide maintenance*: when no factory runs are in flight, inspect unused
local per-run factory cache volumes with `scripts/factory-volumes list` and
sweep all matching unused local volumes with bare
`scripts/factory-volumes cleanup`. Bare cleanup performs a fresh daemon-wide
sweep rather than restricting removal to an earlier list or readiness output,
while leaving in-use, cluster, and unrelated volumes untouched.

Audit Project #4 built-in workflows with `scripts/feature-pipeline audit-project`
and verify repository issue label taxonomy for up to 200 open and closed issues
with `scripts/feature-pipeline audit-labels --all --state all`. Beyond 200
issues, `audit-labels --all --state all` silently truncates without raising an
error for omitted issues.

Routine inspection and board/label audits (read-only):

```sh
scripts/factory-volumes list
scripts/feature-pipeline audit-project
scripts/feature-pipeline audit-labels --all --state all
```

Deliberate host-wide cache sweep (only when no factory runs are in flight):

```sh
scripts/factory-volumes cleanup
```

## Execute and advance

For an authorized issue, add the `feature-pipeline` label or manually dispatch
the `feature-pipeline` workflow with that issue number. Its read-only admission
job runs before credentials, workers, or board writes. A verified non-maintainer
is skipped; a failed permission lookup fails the job instead of skipping it. Delivery jobs serialize
by repository and normalized issue number.

Local entry points retain their existing shapes:

```sh
scripts/feature-pipeline start 10 --slug my-feature --wi WI-010 --scaffold --apply-label
scripts/run-droid-pipeline 10 --repo LesserLasagna/Crust
scripts/feature-pipeline advance 10 --to spec --slug my-feature
scripts/feature-pipeline process-in-review --all --dry-run
```

For automated `In Review` processing (`scripts/process-in-review`, also
`just process-in-review`), including Dependabot `@droid review` /
`@dependabot rebase` automation, bounded review revision handling, safe
squash-merge, Project `#4` `Done` readback, and owned worktree/volume
cleanup, see [Code review](code-review.md#automated-in-review-pr-processing).

The strict stage sequence is `triage -> spec -> implement -> score -> handoff
-> done`. Conflicting labels and invalid jumps fail before mutation.
Spec admission uses `scripts/factory-intake`; score admission requires a clean,
current-head full gate with `gate: PASSED, every step ran`. Handoff requires
independent approve scorer records for that head, finite scores in `[0,1]`,
and scores at least `0.8`. Legacy numeric score flags cannot replace evidence.
Revision and blocked recovery require `--reason` and recheck target guards.

## Delivery and recovery

The implementation PR archives specs, leaves the work-item at handoff, and
references the issue without a closing keyword. It is non-draft. The controller
requires current-head CI, gate, both scorers, a trusted completed Droid
code/security summary bound to the verified `main` base, resolved findings and
threads, and every required PR approval before building a local merge commit of
the verified head tree and pushing it without force to `refs/heads/main`. Main
movement requires normal branch integration and fresh evidence. Workers never
push to `main`, and the controller never force-pushes or bypasses required
checks, reviews, or approvals.

After merge readback, a metadata-only PR from current main changes only the
owned work-item's status. The same checks apply. Done requires this second
merge, verified metadata on main, and strict specs, then issue closure.
If code merged but metadata stalled, report finalization pending.

Resume the same authorized issue through the existing runner. Repeated starts
reuse slug, work-item, branch, project item, and checkpoint. Existing handoff
Draft PRs can be adopted and marked ready; early closing references are removed.
Remote readback is authoritative, and saved reports cannot fabricate passing
evidence. Hosted recovery preserves published checkpoints, not unpublished
edits. Local failed checkouts remain available for diagnosis.

During ordinary `score` retries, if independent scorers return `revise`, the
controller checks any existing PR for blocking review state (formal
`CHANGES_REQUESTED`, human-participated or truncated threads, or unverified bot
threads) before charging the shared `attempts.revision` budget (capped by
`factory/runtime-policy.json`), pushes the checkpoint if needed, re-checks live
PR state after publishing the checkpoint (binding any pre-push verified bot
finding IDs strictly to the exact pushed head when review evidence is absent),
advances to `implement`, runs a bounded worker revision, commits, re-runs the
full gate, and returns to `score`. On a resumed `implement` stage, the
controller re-runs the same live review-state check after `intake` and before
launching the worker.

When a draft PR targeting `main` carries only bot-authored findings with no
blocking state and no review evidence on its draft head, the controller may
safely mark it ready and wait within `external_wait_seconds` for fresh
exact-head review evidence before launching a subsequent scorer revision worker.
When `main` advances during that wait (or before adoption of a ready PR with
stale-base verified bot threads), the controller refreshes the PR through
bounded `main_refresh` attempts (reusing an unpublished local checkpoint that
already integrates current `origin/main` instead of charging a duplicate
attempt) and awaits fresh review evidence before re-scoring or launching a
worker.

During handoff resume, main refresh, and partial score-to-handoff recovery, if
independent scorers return `revise` — or a trusted completed current-head Droid
code/security review on an open implementation PR reports actionable open
findings (without formal `CHANGES_REQUESTED` or human-participated/truncated
threads) — the controller consumes one attempt from `attempts.revision`,
preserves any already gate-verified head before worker launch, re-checks live
PR state and active wait deadline immediately before spawning the worker (and
skips Droid revisions without consuming a slot if findings cleared on the same
head), frames Droid findings as untrusted review data, runs a bounded
`implement` revision, re-verifies handoff artifacts (archived spec and
nonterminal work-item status; active-change tasks and intake when unarchived on
partial handoff), re-runs the full gate, pushes the revised head, and re-scores.
Because a revision replaces the PR head, fresh CI and trusted Droid review
evidence are required for the new head before merge. The controller never
mutates or resolves PR review threads itself: unresolved threads after a clean
review fail closed for manual resolution, and resolved threads without verified
human `User` resolution still block if they contain human replies or truncated
history. Droid review findings and scorer rejections on metadata-only PRs
stop without launching an implementation worker.

`factory/runtime-policy.json` is the budget source: three revision attempts,
three main-refresh attempts, ten minutes per worker/external wait, and a
58-minute controller deadline. The hosted job allows 80 minutes for setup and
controller execution. Exhaustion, cancellation, and failed writes return
nonzero with a same-issue recovery step. Cancellation stops owned processes
and prevents later delivery actions.

Sanitized checkpoints and timing live in `.reports/factory/`; hosted artifacts
retain only top-level JSON reports. Worker prompts, raw issue content, and
credentials are not uploaded. Cleanup targets only owned scratch resources and
uniquely labeled build containers, preserving unrelated work.

New tickets and same-issue intake recovery use the installed `factory-ticket`
or `factory-new` launchers with an explicit repository and user authority,
following the local intake guide. The controller never selects backlog work.
Rollback uses a normal reviewed revert; preserve open PRs and checkpoints and
stop automatic dispatch explicitly.

## Validation

```sh
scripts/test-feature-pipeline
python3 -B -m unittest discover -s scripts/tests -p 'test_factory_*.py'
scripts/in-container just gate
scripts/openspec validate --all --strict
```

Repeat timing, signal, and concurrency cases five to ten times. Only the full
gate completion marker proves the gate ran completely. Offline fixtures are
not live acceptance; a disposable live work-item needs separate authorization.
