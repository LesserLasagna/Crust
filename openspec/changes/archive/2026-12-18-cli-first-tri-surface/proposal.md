# Proposal: 7-Step Core+CLI-First Tri-Surface Delivery Workflow

## Why

GitHub issue `#115` formalizes Crust's anti-drift delivery order so features stay consistent across **Desktop GUI**, **WebAssembly (`wasm32`)**, and **CLI / OpenAPI / MCP** while avoiding unnecessary CLI bloat for pure-UI, browser-only, or internal tooling changes.

## What Changes

- Codify the 7-step delivery order across `factory/factory.yaml`, `factory/stages/*.md`, `factory/scorers/*/scorer.md`, `AGENTS.md`, `CONTRIBUTING.md`, `docs/architecture.md`, and `scripts/build-wiki`:
  1. Spec-first (`openspec/` + `scripts/factory-intake`)
  2. Core + CLI-first TDD (`crust-core`, `crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)
  3. Desktop TDD (`PaintAppState` + native adapters + `egui_kittest`)
  4. WebAssembly TDD/build (`PaintAppState` + `wasm32` adapters + `scripts/build-wasm` + `scripts/test-deploy-web`)
  5. E2E verification and `scripts/in-container just gate`
  6. Docs (`README.md`, `CONTRIBUTING.md`, `docs/architecture.md`, relevant runbooks)
  7. Auto-Wiki (`scripts/build-wiki` + `scripts/test-build-wiki`)
- Upgrade `scripts/check-spec-first` and `scripts/test-spec-first` to require Tri-Surface Parity (Desktop GUI, WebAssembly, CLI/OpenAPI/MCP) on active changes while adding `web-only:` and `desktop-only:` escape hatches alongside existing ones.
- Keep one unified `rust-devcontainer` (separate CI fan-out/fan-in + E2E sidecar tracked in `#116`).

## Cross-Spec Impact

- `factory-pipeline`: upgrades `Dual-Surface Feature Parity Enforcement` to Tri-Surface Parity and adds `Ordered Core+CLI-First Delivery Progression`.
- `crust-cli`, `crust-api`, `crust-mcp`, `paint-ui`, `canvas-core`, `png-io`: unchanged at runtime; future changes follow the stricter 7-step delivery order and tri-surface check.

## Surface Parity

- internal-only: updates factory workflow specifications, stage prompts, scorer rubrics, offline spec validators, documentation, and wiki generator text without changing end-user canvas runtime behavior.
