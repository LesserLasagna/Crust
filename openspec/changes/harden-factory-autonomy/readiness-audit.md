# Targeted factory readiness audit

This is dated planning evidence from the audit on 2026-12-15, not a complete
Factory readiness evaluation or proof of autonomous delivery.

## Verified

- Local pinned-container preflight passed.
- Existing offline feature-pipeline tests passed: 16 tests.
- Strict validation of the four existing living specs passed.
- The configured Factory key produced a real code/security review summary in
  [probe PR #40](https://github.com/LesserLasagna/Crust/pull/40#issuecomment-7759137751);
  [run 49717748295](https://github.com/LesserLasagna/Crust/actions/runs/49717748295)
  succeeded. The unmerged probe PR was closed and its branch removed.
- Main requires an up-to-date gate and resolved review threads. Queued
  auto-merge is disabled; protected immediate merging remains the proposed path.

## Observed gaps

- The runtime delegates orchestration and scoring to one privileged worker,
  marks metadata done before delivery, and stops at a draft PR.
- Successful worker exit has no sufficient postcondition check; project
  failures can become warnings and scores above one pass existing guards.
- Workflow admission mutates before actor authorization. Event-specific
  concurrency does not serialize manual and issue events together.
- The probe reviewer could not pull the pinned image and did not run tests.
  Check creation returned HTTP 403. A successful summary is not a full gate.
- Effective controller/reviewer token permissions and Project #4 access still
  need environment-specific verification, not merely secret-name checks.

## Not run or not established

- Isolated-worker binary compatibility and full autonomous two-PR delivery.
- The full repository gate for an implementation of this proposal.
- A new global readiness evaluation. The historical 93.1% result is not a
  current score and must not be reused as one.

The proposed fixes and acceptance criteria live in `design.md`, both delta
specs, and `tasks.md`. No runtime fix is implemented by this planning change.
