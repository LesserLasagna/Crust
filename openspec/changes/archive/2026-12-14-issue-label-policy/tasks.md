# Tasks: Issue Label Taxonomy Policy (`issue-label-policy`)

## 1. Label Audit & Tests (`scripts/`, `justfile`)
- [x] Add `audit-labels` subcommand (`<issue>` and `--all [--state open|all]`) to `scripts/feature-pipeline` and expose `just audit-labels`.
- [x] Add deterministic offline tests for compliant and non-compliant label sets in `scripts/test-feature-pipeline`.

## 2. CI & Live Repo Verification
- [x] Update `.github/workflows/feature-pipeline.yml` to run `label-policy` on `issues` (`opened`, `labeled`, `unlabeled`) while keeping `board-intake` gated on `labeled` + `feature-pipeline`.
- [x] Run `scripts/test-feature-pipeline`, `scripts/feature-pipeline audit-labels --all --state all`, `scripts/factory-intake issue-label-policy`, and `scripts/in-container --no-fetch just gate`.

## 3. OpenSpec Archive
- [x] Archive `issue-label-policy` into `openspec/specs/factory-pipeline/spec.md` via `scripts/openspec archive issue-label-policy --yes` before merging PR.
