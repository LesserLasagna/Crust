---
name: Feature Pipeline
description: Walks issues labeled feature-pipeline through guarded Crust board stages.
triggers:
  - type: github_issue
    events:
      - labeled
    label: feature-pipeline
blueprint:
  start: triage
---

When a GitHub issue receives the `feature-pipeline` label in `LesserLasagna/Crust`:

1. `.github/workflows/feature-pipeline.yml` makes a read-only `board-intake`
   decision: authorize the triggering maintainer and verify an open non-PR issue.
   Manual dispatch uses the same checks. Rejected events perform no admission writes.
2. `droid-pipeline` verifies required credentials and Project #4 access, warms
   the pinned cache, checks readiness, and then synchronizes labels. A missing
   prerequisite fails explicitly rather than reporting a successful skipped run.
   Worker inference isolation currently blocks autonomous execution; providing
   `FACTORY_API_KEY` alone does not make it safe or ready.
3. `scripts/run-droid-pipeline` admits the issue idempotently, verifies board
   readback, and invokes isolated stage workers. The controller owns commits,
   exact-head gate/scorer evidence, checkpoints, and protected delivery.
4. The controller delivers a non-draft implementation PR, then a metadata-only
   PR. Both require current-head validation and trusted code/security review.
   Only verified finalization on main permits `stage:done` and issue closure.
5. Process work items serially (`board.maxInFlight: 1`) through the complete
   [handoff](../../stages/handoff.md), including independent review, both protected
   squash merges, issue closure, `audit-labels`, and `audit-project`, before
   starting the next item. PRs are ready by default; unresolved uncertainty
   requires a draft that cannot advance to delivery.

Local `scripts/feature-pipeline advance` uses the same guards: strict intake
before implementation, exact-commit full-gate evidence before scoring,
independent scorer evidence before handoff, and `factory-delivery done` plus
strict OpenSpec validation before done. Legacy numeric score flags cannot
replace scorer evidence. Blocking requires a reason; recovery rechecks the
target stage guards. Set `FACTORY_PROJECT_NUMBER=4` for Project #4 readback.

See [the operator runbook](../../../docs/automation.md) for credentials,
CLI guards, same-issue recovery, deadlines, and rollback, and
[Code review](../../../docs/code-review.md) for independent fallback review
when Droid skips or hits quota. The controller never selects another backlog
issue or bypasses branch protection.
