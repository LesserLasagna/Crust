# Work Item WI-031: Enforce 7-Step Core+CLI-First Tri-Surface Delivery Workflow (#115)

- **Issue:** #115 (`feat(factory): enforce 7-step core+CLI-first tri-surface delivery workflow`)
- **Stage:** `done`
- **Owner:** LesserLasagna
- **Spec:** `openspec/changes/archive/2026-12-18-cli-first-tri-surface/` -> `openspec/specs/factory-pipeline/spec.md`

## Acceptance Criteria

1. `factory/factory.yaml`, `factory/stages/*.md`, and `factory/scorers/*/scorer.md` codify the 7-step Core+CLI-First delivery order (Spec-first -> Core+CLI TDD -> Desktop TDD -> WebAssembly TDD/build -> E2E -> Docs -> Auto-Wiki) with explicit surface escape hatches (`gui-only:`, `web-only:`, `desktop-only:`, `cli-only:`, `api-only:`, `mcp-only:`, `internal-only:`).
2. `openspec/specs/factory-pipeline/spec.md` and `openspec/config.yaml` upgrade Dual-Surface Parity to Tri-Surface Parity (Desktop GUI, WebAssembly, CLI/OpenAPI/MCP) and document the 7-step ordering.
3. `scripts/check-spec-first` enforces Tri-Surface Parity on active changes and accepts `web-only:` / `desktop-only:`, with offline coverage in `scripts/test-spec-first`.
4. `AGENTS.md`, `CONTRIBUTING.md`, `docs/architecture.md`, and `scripts/build-wiki` stay aligned with the workflow, single unified `rust-devcontainer` decision, and `crust-core` + `PaintAppState` anti-drift seam.
5. `scripts/test-spec-first`, `scripts/test-build-wiki`, `scripts/test-feature-pipeline`, OpenSpec strict validation, and `just gate` pass cleanly.
