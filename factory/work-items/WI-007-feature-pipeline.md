# WI-007: End-to-End Label-Triggered Feature Pipeline (`feature-pipeline`)

- **Status**: `ready`
- **GitHub Issue**: `#10` (`feat(factory): add end-to-end feature-pipeline triggered by label`)
- **OpenSpec Change**: [`openspec/changes/feature-pipeline/`](../../openspec/changes/feature-pipeline/proposal.md)
- **Area**: `scripts/`, `.github/workflows/`, `factory/`, `openspec/`
- **Target Branch**: `feat/feature-pipeline`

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
- [ ] `scripts/factory-intake feature-pipeline` exits `0`.
- [ ] `scripts/test-feature-pipeline` passes all transition, guard, loop-back, and blocked-recovery tests.
- [ ] `scripts/in-container --no-fetch just gate` passes cleanly (`shellcheck`, `actionlint`, `typos`, `editorconfig`, `gitleaks`, `clippy`, `nextest`, `>= 90%` coverage).
- [ ] OpenSpec change archived into `openspec/specs/factory-pipeline/spec.md` on handoff.
