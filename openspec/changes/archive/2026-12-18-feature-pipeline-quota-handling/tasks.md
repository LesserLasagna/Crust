# Tasks: Feature Pipeline Quota Handling & Main Signal Hygiene (#105)

- [x] Author OpenSpec updates in `openspec/specs/factory-pipeline/spec.md`, `openspec/changes/archive/2026-12-18-feature-pipeline-quota-handling/`, and `factory/work-items/WI-027-feature-pipeline-quota-handling.md`.
- [x] Update `scripts/run-droid-pipeline` with HTTP `402`/`429` quota classification, reset hint extraction, `stage:blocked` pause, `::warning::`, `$GITHUB_STEP_SUMMARY`, and `FACTORY_NONFATAL_QUOTA` handling.
- [x] Update `.github/workflows/feature-pipeline.yml` (`FACTORY_NONFATAL_QUOTA: "1"` and `label-policy` warning hygiene on `issues` events).
- [x] Add offline regression tests to `scripts/test-feature-pipeline`, validate OpenSpec + `shellcheck` + `just gate`, and open/review/merge PR closing `#105`.
