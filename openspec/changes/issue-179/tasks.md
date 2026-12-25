# Tasks: Document Cache Volume Hygiene and Board Audit Commands

## 1. Spec-first

- [x] 1.1 Author OpenSpec change artifacts (`.openspec.yaml`, `proposal.md`, `specs/factory-pipeline/spec.md`, `design.md`, `tasks.md`) and work item `WI-032` with `## Cross-Spec Impact` and `internal-only:` `## Surface Parity` justification.

## 2. Core + CLI-first TDD

Skipped under the `internal-only:` surface parity exception: no changes to `crust-core`, `crust-cli`, `openapi/crust-api.yaml`, or `crust-mcp`.

## 3. Desktop TDD

Skipped under the `internal-only:` surface parity exception: no changes to `crust-app` or `PaintAppState`.

## 4. WebAssembly TDD/build

Skipped under the `internal-only:` surface parity exception: no changes to `wasm32` targets or browser assets.

## 5. E2E & Gate

- [x] 5.1 After completing Section 6 documentation updates, run `cargo xtask check`, `typos`, `editorconfig-checker`, `scripts/check-spec-first cross-specs`, and `scripts/openspec validate --all --strict --no-interactive` and confirm zero findings.
- [x] 5.2 Run `scripts/in-container just gate` and confirm it prints `gate: PASSED, every step ran` with the >=90% line-coverage floor intact and no changes to `Cargo.toml`, `Cargo.lock`, `deny.toml`, or governance control files.

## 6. Docs

- [x] 6.1 Add a concise `### Cache volume hygiene and board audits` subsection under `## Prerequisites` in `docs/automation.md` documenting `scripts/factory-volumes list` and `scripts/factory-volumes cleanup` (referencing the `orphaned-volumes` offline readiness check), and `scripts/feature-pipeline audit-project` and `scripts/feature-pipeline audit-labels --all --state all`, using exact existing repository paths.

## 7. Auto-Wiki

Skipped under the `internal-only:` surface parity exception: no end-user Paint tools, shortcuts, or desktop/browser workflows change in `scripts/build-wiki`.
