# Crust Open Factory Spec

This directory defines Crust's software factory according to the
[Open Factory Spec](https://github.com/warpdotdev/open-factory-spec)
(`schemaVersion: "0.1"`).

## Layout

- `factory.yaml` — Root manifest, repository scope, runner defaults, and
  the 5-stage blueprint (`triage -> spec -> implement -> score -> handoff`).
- `runtime-policy.json` — Versioned protected-delivery mode and finite execution
  budgets. `python3 scripts/factory-contract <repository-path>` checks the
  supported literal manifest, references, board mapping, policy, and kit pins.
  It is not a generic YAML parser or upstream schema validation.
- `python3 scripts/factory-evidence --help` describes strict worker, scorer, and
  checkpoint JSON validation. Structural validity does not prove a gate,
  review, or merge; the controller must independently check live postconditions.
- `scripts/factory-readiness --offline [--json]` checks local prerequisites
  without using model credits or changing remote state. A required blocked or
  not-run check exits nonzero; optional untested key/delivery evidence remains
  visibly not-run. `--tree <repository-path>` targets another checkout.
  Preflight requires the host sandbox, a valid manifest, disposable build caches,
  and disposable reports. Like the normal container launcher, it fetches locked
  dependencies into that private cache before offline validation, then removes
  owned containers and volumes. It never writes shared build caches.
  `--online` additionally reads effective user/token capabilities, project
  permissions, main protection and workflow triggers, secret metadata, and
  recent trusted review evidence. Unverifiable token permissions block delivery
  readiness rather than falling back to `GITHUB_TOKEN`. Offline readiness also
  blocks on `orphaned-volumes` when an interrupted run left unused per-run
  `crust-factory-cargo-*`/`crust-factory-target-*` cache volumes behind;
  `python3 scripts/factory-volumes list [--owner <run>] [VOLUME ...]` reports
  them and `python3 scripts/factory-volumes cleanup [--owner <run>] [--release-abandoned-lease] [VOLUME ...]`
  removes only matching unused local factory-named volumes without `--force`
  (with `--release-abandoned-lease` explicitly releasing exited fetch-lease
  containers for the named `--owner` after a hard kill), never touching in-use,
  unselected, cluster, or unrecognized ones.
- `runners/rust-devcontainer.yaml` — Pinned container execution environment
  matching `.devcontainer/compose.yaml`.
- `workers/` — Role definitions (`foreman`, `architect`, `implementer`,
  `reviewer`).
- `stages/` — Stage-level prompt contracts referenced by the blueprint.
- `scorers/` — Quality and spec-conformance rubrics with a `0.8` passing bar.
- `automations/` — Declarative GitHub issue triage and `feature-pipeline`
  board triggers.
- `work-items/` — Ordered backlog items built by the factory (`WI-001`..`WI-007`).

## Label-Triggered Board Pipeline

`scripts/feature-pipeline` synchronizes GitHub issue `stage:*` labels (`triage`,
`spec`, `implement`, `score`, `handoff`, `done`, `blocked`), enforces stage
guards (`factory-intake`, `just gate`, scorer bars `>= 0.8`, strict OpenSpec
validation), posts terse board status comments, and optionally syncs Project #4
(`FACTORY_PROJECT_NUMBER=4`). Run its offline test suite with
`scripts/test-feature-pipeline` (or `just test-pipeline`).

## Controller execution and recovery

`scripts/run-droid-pipeline <issue> --repo LesserLasagna/Crust` owns one
issue lock and a repository admission lock shared with the label CLI. Both
locks propagate to controller children. Admission enforces WIP=1: another
issue with any `stage:*` label, with or without `feature-pipeline`, occupies
the slot until it is closed at `stage:done` with passing
label and configured project closeout audits. It verifies the triggering actor
and effective user token before admission. It never chooses backlog work.
The runner must supply Droid, the pinned build environment, OpenSpec, and a
configured Git identity. A missing prerequisite blocks execution; the controller
does not install repairs or replace the configured author.

Workers run in disposable capability-free containers with a fresh HOME, no
forge credentials, and no Docker socket. They return strict artifacts/results.
The controller verifies scope, OpenSpec admission, commits, full-gate evidence
and independent scorer records for the exact head. Numeric CLI scores cannot
replace those records.

Worker inference is brokered per run (`scripts/factorylib/broker.py`): before
starting a worker, the controller creates a per-run Docker `--internal`
network, mints an ephemeral CA and allowlisted Factory leaf certificates, and
starts a capability-free HTTPS CONNECT broker container that alone holds the
upstream `FACTORY_API_KEY`. Workers join only that internal network (no direct
egress), trust only the mounted public ephemeral CA, and receive a disposable
per-run session token instead of the upstream key. The broker rejects `CONNECT`
to non-allowlisted hosts, swaps only the verified session token in auth headers
for the upstream key over verified TLS, and redacts any reflected key.
Readiness verifies this topology (`worker-inference-isolation`) without
performing a model request, and run cleanup removes the broker container,
internal network, and ephemeral certificates.

Programs that read a candidate tree as data (`factory-intake`, OpenSpec, the
gate launcher, Git hooks) come from the controller's own checkout, never from
the candidate branch. The shared OpenSpec launcher runs `FACTORY_OPENSPEC_BIN`
with the selected tree as its working directory and exposes its fallback image
with `--print-image`.
The default gate rejects candidate changes to its trusted recipe and gate script.
Hooks run from `FACTORY_HOOKS_DIR`, or this checkout's
`.githooks`, with `GH_TOKEN`, `GITHUB_TOKEN`, `PIPELINE_GH_TOKEN` and
`FACTORY_API_KEY` removed from their environment. Pushes read the token
through a credential helper from a private `0600` file outside the checkout.
Gate and scorer evidence lives outside the candidate tree, in
`FACTORY_EVIDENCE_DIR` or `$XDG_STATE_HOME/crust-factory/evidence`
(default `~/.local/state/crust-factory/evidence`). Each run uses its own Cargo
and gate-target volumes. Cleanup removes and verifies run-owned containers
before removing their volumes, including after cancellation or timeout.

At handoff, the implementation PR contains archived specs and a work-item still
at `handoff`. It references, but does not close, the issue. A current-head gate,
both scorers, executed Droid preflight/review steps, a trusted code/security
summary, and resolved threads precede protected exact-head squash merging.
Review evidence binds the PR number, head, base ref, and base SHA to its run;
retargeting requires a new review through the workflow's `edited` trigger.
It counts only when the head's `droid-review.yml` matches main's,
and only same-repository PRs are recovered; a fork PR with the same branch name
is ignored. A PR linked to close the issue is not merged.
Draft handoff PRs can be adopted and marked ready; early closing references
are removed. Main movement requires normal branch integration and fresh evidence.

Automatic delivery merges through an atomic destination guarantee: after
exact-head, main-target and review-thread readback, the controller builds the
merge commit locally from the verified head tree and pushes it without force to
`refs/heads/main` only. A concurrent retarget or head change cannot redirect or
alter what lands, and a rejected (non-fast-forward) update revalidates against
the new main. Online readiness reports `atomic-merge-destination` separately
from branch protection, passing only when real remote evidence shows the
controller identity may update `refs/heads/main` under every active
pull-request ruleset. A separately authorized merge can still be recovered only
after exact-head, exact-base, main-target and merge-ancestry readback matching
its previously verified checkpoint record; this logic is covered by offline
tests, not evidence that automatic delivery has been exercised. Whenever
`worker-inference-isolation` (or any other readiness check) is blocked, neither
hosted dispatch nor `scripts/run-droid-pipeline` reaches that recovery path,
even if both PRs are already merged and no worker invocation is needed.

After confirmed implementation merge, a metadata-only PR from current main
changes only this work-item's status. The same quality/review/protection checks
apply. `stage:done` and issue closure require its merge, current-main metadata,
and strict specs. After confirming issue closure, the controller runs the label
and project audits. A failed audit leaves delivery incomplete on that closed
issue and retains the checkout; retry closeout on the same issue.
`scripts/factory-delivery done --tree <repository-path>
--repo LesserLasagna/Crust --issue <number> --slug <change-name>` verifies the
remote terminal contract independently of saved reports. It refuses a checkout
with uncommitted or untracked files, since strict validation reads them.

Budgets come from `runtime-policy.json`. Timeouts, cancellation, failed writes,
and exhausted retries retain the issue/PR and an explicit blocker. Remote
checkpoint comments contain sanitized identity and verified published heads;
restored reports never substitute for gate/scorer/review execution. A hosted
restart resumes the published branch or metadata PR, not unpublished edits.
Local failed worker/checkouts remain available for diagnosis. Success removes
only owned scratch directories; build containers carry a unique run label and
are cleaned by that label. Unrelated resources remain untouched.

Private local reports live under `.reports/factory/`. CI retains only sanitized
top-level JSON checkpoints/readiness reports, not raw issue payloads, worker
prompts, transcripts, or credentials. The existing hosted CLI bootstrap is
separate from worker execution; it is not an environment-repair permission.
Hosted execution also requires Git identity configured by its environment.
The workflow uses the maintainer-provided `FACTORY_GIT_NAME` and
`FACTORY_GIT_EMAIL` repository variables only when its fresh runner has no
identity. See [the operator runbook](../docs/automation.md) for setup and recovery.

New ticket creation and same-issue resume/redispatch use the installed local
`factory-ticket` / `factory-new` intake launchers with explicit repository and
user authority. No automatic ticket creation, dependency approval, forge-setting
change, or backlog selection is part of this controller.

Rollback is a normal reviewed revert. Stop automatic dispatch explicitly and
preserve open PRs/checkpoints; never rewrite published history or bypass required checks, reviews, or approvals.
Live end-to-end acceptance still requires a separately authorized disposable
work-item. Offline fixtures and readiness alone are not proof of live delivery.
