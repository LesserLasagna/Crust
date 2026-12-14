# Tasks: End-to-End Feature Pipeline (`feature-pipeline`)

## 1. Pipeline CLI & Offline Test Suite (`scripts/`)
- [x] Implement `scripts/feature-pipeline` (`sync-labels`, `start`, `status`, `advance`, `run`) with strict stage transitions, mechanical guards, atomic `stage:*` label sync, terse comments, optional Project #4 sync, and `shellcheck` compliance.
- [x] Implement `scripts/test-feature-pipeline` testing every valid transition, invalid stage jump, guard failure, `score -> implement` loop-back, `blocked` / unblock, and `start`/`status` with stubbed CLI binaries.

## 2. GitHub Actions, Factory Manifest & Docs
- [x] Add `.github/workflows/feature-pipeline.yml` (`test-pipeline` on push/PR + `board-intake` on `issues: [labeled]` for `feature-pipeline` and `workflow_dispatch`), `actionlint`-clean.
- [x] Update `factory/factory.yaml` with `board:` stage-to-label mappings and Project #4 reference; add `factory/automations/feature-pipeline/automation.md`; update `factory/automations/issue-triage/automation.md`, `factory/README.md`, `README.md`, and `justfile`.

## 3. Verification & OpenSpec Archive
- [x] Verify `scripts/test-feature-pipeline` exits `0`.
- [x] Verify `scripts/factory-intake feature-pipeline` prints `APPROVED`.
- [x] Verify `scripts/in-container --no-fetch just gate` prints `gate: PASSED, every step ran` (including `shellcheck` and `actionlint`).
- [x] On handoff, archive `feature-pipeline` into `openspec/specs/factory-pipeline/spec.md` via `scripts/openspec archive feature-pipeline --yes` and mark `WI-007` done.
