# Work Item WI-027: Feature Pipeline Quota Handling & Main Signal Hygiene (#105)

- **Issue:** #105 (`fix(ci): handle Droid quota/402 and non-fatal pipeline states without failing feature-pipeline on main`)
- **Stage:** `done`
- **Owner:** LesserLasagna
- **Spec:** `openspec/changes/archive/2026-12-18-feature-pipeline-quota-handling/` -> `openspec/specs/factory-pipeline/spec.md`

## Acceptance Criteria

1. `scripts/run-droid-pipeline` detects Factory Droid HTTP `402` / `429` quota or rate-limit failures, extracts any reset hint, advances the issue to `stage:blocked` with the quota reason, emits `::warning::`, writes `$GITHUB_STEP_SUMMARY` when set, and exits `75` (or `0` when `FACTORY_NONFATAL_QUOTA=1`), while still exiting `1` on non-quota crashes.
2. `.github/workflows/feature-pipeline.yml` enables `FACTORY_NONFATAL_QUOTA: "1"` on `droid-pipeline` and logs `issues`-event `label-policy` violations as `::warning::` + `$GITHUB_STEP_SUMMARY` without failing `main` workflow notifications.
3. Offline regression tests in `scripts/test-feature-pipeline` cover simulated HTTP `402` (`resets in 2h 18min`), HTTP `429`, non-quota `exit 1`, and happy-path runs, and `shellcheck` + `actionlint` pass under `just gate`.
