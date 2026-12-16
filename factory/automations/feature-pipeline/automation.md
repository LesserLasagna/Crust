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
3. `scripts/run-droid-pipeline` admits the issue idempotently, verifies board
   readback, and invokes isolated stage workers. The controller owns commits,
   exact-head gate/scorer evidence, checkpoints, and protected delivery.
4. The controller delivers a non-draft implementation PR, then a metadata-only
   PR. Both require current-head validation and trusted code/security review.
   Only verified finalization on main permits `stage:done` and issue closure.

See [the operator runbook](../../../docs/automation.md) for credentials,
CLI guards, same-issue recovery, deadlines, and rollback. The controller never
selects another backlog issue or bypasses branch protection.
