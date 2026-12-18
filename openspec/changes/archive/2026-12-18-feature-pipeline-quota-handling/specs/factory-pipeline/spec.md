# Delta Specification: Feature Pipeline Quota Handling (#105)

## ADDED Requirements

### Requirement: Non-Fatal Quota Pause and Main Branch Signal Hygiene
`scripts/run-droid-pipeline` SHALL classify Droid HTTP `402`/`429` quota errors, move the issue to `stage:blocked` with any reset hint, emit `::warning::`, and exit `75` (or `0` when `FACTORY_NONFATAL_QUOTA=1`, preserving exit `1` for crashes). `.github/workflows/feature-pipeline.yml` SHALL set `FACTORY_NONFATAL_QUOTA=1` and log `issues`-event `label-policy` violations via warnings and `$GITHUB_STEP_SUMMARY` without marking `main` red.

#### Scenario: Droid HTTP 402 or 429 quota exhaustion pauses cleanly without failing main CI
- GIVEN `scripts/run-droid-pipeline` invoking `droid` on issue `#87` when Droid fails with HTTP `402` (`resets in 2h 18min`) or `429`
- WHEN `FACTORY_NONFATAL_QUOTA=0` vs `FACTORY_NONFATAL_QUOTA=1`
- THEN the issue receives `stage:blocked` with the reset hint, `::warning::` and `$GITHUB_STEP_SUMMARY` are emitted, default mode exits `75`, and `FACTORY_NONFATAL_QUOTA=1` exits `0`

#### Scenario: Non-quota runner crash preserves exit 1 and label-policy warns cleanly on main
- GIVEN a generic non-quota Droid crash (`exit 1`) or an `issues`-event `label-policy` mismatch
- WHEN `scripts/run-droid-pipeline` or `label-policy` runs in CI
- THEN a genuine non-quota crash still advances to `stage:blocked` and exits `1`, while `issues`-event `label-policy` reports exact violations via `::warning::` and `$GITHUB_STEP_SUMMARY` without triggering false `main` failure alerts
