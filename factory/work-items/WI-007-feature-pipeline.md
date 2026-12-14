# WI-007: End-to-End Label-Triggered Feature Pipeline (`feature-pipeline`)

- **Status**: `done`
- **GitHub Issue**: `#10` (`feat(factory): add end-to-end feature-pipeline triggered by label`)
- **OpenSpec Change**: Archived at `openspec/changes/archive/2026-12-14-feature-pipeline/`; requirements synced into `openspec/specs/factory-pipeline/spec.md`
- **Area**: `scripts/`, `.github/workflows/`, `factory/`, `openspec/`
- **Branch / Commit**: `feat/feature-pipeline` (`5db9ab1`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake feature-pipeline
```

## Scope
Build the full `feature-pipeline` orchestrator (`scripts/feature-pipeline`),
deterministic offline test suite (`scripts/test-feature-pipeline`), GitHub
Actions workflow (`.github/workflows/feature-pipeline.yml`), and Open Factory
Spec board wiring (`factory/factory.yaml`,
`factory/automations/feature-pipeline/automation.md`) so any issue labeled
`feature-pipeline` tracks cleanly through `triage -> spec -> implement -> score -> handoff -> done`.

## Acceptance Criteria
- [x] `scripts/factory-intake feature-pipeline` exits `0`.
- [x] `scripts/test-feature-pipeline` passes all transition, guard, loop-back, and blocked-recovery tests.
- [x] `scripts/in-container --no-fetch just gate` passes cleanly (`shellcheck`, `actionlint`, `typos`, `editorconfig`, `gitleaks`, `clippy`, `nextest`, `>= 90%` coverage).
- [x] OpenSpec change archived into `openspec/specs/factory-pipeline/spec.md` on handoff.
