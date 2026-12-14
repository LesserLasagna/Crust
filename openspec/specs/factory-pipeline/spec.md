# factory-pipeline Specification

## Purpose

Defines Crust's label-triggered feature pipeline (`feature-pipeline`), its strict factory board state machine, mechanical stage admission/quality guards, and GitHub issue/CI synchronization.

## Requirements

### Requirement: Feature Pipeline Label Trigger and Board Initialization
`scripts/feature-pipeline start` SHALL activate any GitHub issue carrying the `feature-pipeline` trigger label (applying it if `--apply-label` is set), assign `stage:triage` when no `stage:*` label exists, scaffold a local `factory/work-items/WI-*.md` entry and OpenSpec change slug when requested, and post a terse board checklist comment.

#### Scenario: Initialize pipeline on labeled issue
- GIVEN an open GitHub issue `#10` without any `stage:*` label
- WHEN `scripts/feature-pipeline start 10 --slug my-feature --apply-label` runs
- THEN `feature-pipeline` and `stage:triage` labels are applied to `#10`, a board checklist comment is posted without AI attribution, and local work-item/change scaffolding can be created cleanly

### Requirement: Strict Board Stage State Machine
`scripts/feature-pipeline advance` SHALL enforce the Crust factory board progression `triage -> spec -> implement -> score -> handoff -> done`, allowing `score -> implement` revision loops and transitions to or from `blocked` with an explicit `--reason`, while rejecting invalid stage jumps with a non-zero exit code.

#### Scenario: Reject skipping spec from triage
- GIVEN an issue currently at `stage:triage`
- WHEN `scripts/feature-pipeline advance 10 --to implement` is invoked
- THEN the command exits non-zero and leaves the `stage:triage` label unchanged

#### Scenario: Allow score revision loop and blocked recovery
- GIVEN an issue currently at `stage:score`
- WHEN `scripts/feature-pipeline advance 10 --to implement --reason "reviewer requested fixes"` runs, or transitions to `stage:blocked --reason "..."` and back to `stage:implement`
- THEN the `stage:*` labels transition atomically and the reason is recorded on the issue board comment

### Requirement: Mechanical Stage Admission and Quality Guards
`scripts/feature-pipeline` SHALL block stage advancement unless each stage's mechanical check passes: `spec -> implement` MUST pass `scripts/factory-intake <slug>`, `implement -> score` MUST pass the configured gate command, `score -> handoff` MUST record `code-quality >= 0.8` and `spec-conformance >= 0.8`, and `handoff -> done` MUST pass strict OpenSpec validation.

#### Scenario: Block implement transition when OpenSpec admission fails
- GIVEN an issue at `stage:spec` whose OpenSpec change fails `scripts/factory-intake`
- WHEN `scripts/feature-pipeline advance 10 --to implement --slug bad-change` is called
- THEN `factory-intake` failure aborts the transition before modifying any GitHub labels

#### Scenario: Enforce scorer thresholds before handoff
- GIVEN an issue at `stage:score` with `--code-score 0.5 --spec-score 1.0`
- WHEN `scripts/feature-pipeline advance 10 --to handoff` is called
- THEN the transition fails non-zero because both scores must be at least `0.8`

### Requirement: GitHub Issue Board Synchronization and CI Automation
`scripts/feature-pipeline` SHALL keep `stage:*` labels mutually exclusive on an issue (`sync-labels` idempotently provisions all labels), and `.github/workflows/feature-pipeline.yml` SHALL initialize `stage:triage` on `issues: [labeled]` events for `feature-pipeline` while running `scripts/test-feature-pipeline` on pushes and pull requests.

#### Scenario: Offline test suite exercises full pipeline contract
- GIVEN stubbed `gh`, `factory-intake`, `just gate`, and `openspec` binaries injected via environment variables
- WHEN `scripts/test-feature-pipeline` executes
- THEN it verifies `sync-labels`, `start`, `status`, every valid stage transition, rejected jumps, guard failures, loop-back, and `blocked` recovery with exit code `0`

### Requirement: Repository Issue Label Taxonomy Policy
Every issue in `LesserLasagna/Crust` SHALL carry exactly one `type:*` label (`type: feature`, `type: bug`, `type: chore`, `type: docs`, `type: incident`), at least one `area:*` label (`area: core`, `area: io`, `area: ui`, `area: ci`, `area: deps`, `area: telemetry`), and either one priority label (`P0`, `P1`, `P2`, `P3`) or `needs-triage`.

#### Scenario: Audit accepts compliant labeled issues
- GIVEN an issue carrying `type: feature`, `area: ui`, and either `P2` or `needs-triage`
- WHEN `scripts/feature-pipeline audit-labels <issue>` executes
- THEN the command exits `0` and reports the issue as compliant

#### Scenario: Audit rejects missing or duplicate taxonomy labels
- GIVEN an issue missing `type:*`, carrying duplicate `type:*` labels, missing `area:*`, or missing both `P0`-`P3` and `needs-triage`
- WHEN `scripts/feature-pipeline audit-labels` inspects that issue or `--all`
- THEN it prints the exact per-issue label violations to stderr and exits `1`

#### Scenario: CI workflow enforces label taxonomy on issue events
- GIVEN an issue opened, labeled, or unlabeled on GitHub
- WHEN `.github/workflows/feature-pipeline.yml` runs the `label-policy` job
- THEN `scripts/feature-pipeline audit-labels <issue>` validates the issue's taxonomy automatically
