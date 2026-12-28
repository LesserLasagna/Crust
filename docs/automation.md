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
```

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

During ordinary `implement`/`score` recovery, handoff resume, main refresh, and
partial score-to-handoff recovery, if independent scorers return `revise` on the
implementation head, the controller checks live PR review state, consumes one
attempt from the shared persisted `attempts.revision` budget (capped by
`factory/runtime-policy.json`), preserves any already gate-verified head before
worker launch, re-checks live PR review state immediately before spawning the
worker, runs a bounded `implement` revision with the scorer findings,
re-verifies handoff artifacts (archived spec, nonterminal work-item status,
active-change tasks/intake when unarchived), re-runs the full gate, pushes the
revised head, and re-scores. During implementation delivery, if an open PR has
no formal `CHANGES_REQUESTED`, no bot-resolved thread with human participation,
a trusted completed current-head Droid review reports actionable open findings,
and every unresolved review thread is strictly a bot-authored
`droid-finding:v1` thread with no human replies whose finding ID is open in the
current-head review state, those findings enter the same bounded
`attempts.revision` budget as untrusted review data (evaluated before final
merge-approval enforcement, while approval still gates merge). The revised
commit passes handoff invariants, the full gate, independent scorers, and remote
push while the controller remains strictly read-only on PR review threads: it
never calls `resolveReviewThread` or posts thread replies, leaving independent
verification and thread auto-resolution to the fresh exact-head `droid-review`
run (whose patched `resolveDroidThread` refreshes only the target thread by node ID
before replying and again immediately before resolving, preserves refresh error
reporting and retries, tracks actual fixed-reply publication, and skips
mutation whenever any non-Droid reply is present). Delivery also independently
inspects lightweight author metadata and resolver identity on resolved threads
across both list and detail snapshots: unless a verified human `User` resolved
the thread (`resolvedBy` is `null` or a bot login), any non-bot reply or
truncated comment history still fails closed before worker launch or merge.
Owned-branch PR discovery inspects all same-repository non-closed PRs before
validating `main` as the base so retargeted PRs fail closed instead of
bypassing review vetoes. Post-push re-checks consult any completed current-head
review, fail closed on review verification errors or external PR head drift,
and fall back to pre-push verified finding IDs only when current-head review
evidence is genuinely absent on the exact pushed checkpoint head. If any review
thread still remains unresolved after a clean current-head review, delivery
fails closed for manual resolution so no concurrent human objection or PR drift
can be silently resolved. Formal `CHANGES_REQUESTED`, any retargeted PR, any
human-authored or human-participated thread (unresolved or non-human-resolved)
on any existing PR (draft or ready, checked after `intake` on resumed
`implement` stage, during `score` recovery, adoption, partial handoff recovery,
and immediately before every implementation revision worker launch), any
unresolved bot thread whose finding ID is not open in a trusted current-head
review state (while safely marking a clean draft PR ready for review during
adoption or before a subsequent scorer revision worker and waiting within the
bounded external wait budget for fresh current-head review evidence), any
finding on a metadata-only PR, or an exhausted revision or wait budget fails
closed without launching a worker or mutating threads.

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
