# factory-pipeline Delta Specification

## ADDED Requirements

### Requirement: Ordered Core+CLI-First Delivery Progression
Behavioral work items SHALL follow the 7-step order by default: Spec-first, Core+CLI TDD (`crust-core`/`crust-cli`/`openapi`/`crust-mcp`), Desktop TDD (`egui_kittest`), WebAssembly TDD/build (`PaintAppState`, `scripts/build-wasm`, `scripts/test-deploy-web`), E2E and `just gate`, Docs, and Auto-Wiki (`scripts/build-wiki`), skipping only surfaces with justified `## Surface Parity` exceptions.

#### Scenario: Work item follows ordered Core+CLI-first steps
- GIVEN a behavioral work item touching shared canvas or document logic
- WHEN it progresses through `triage`, `spec`, `implement`, `score`, and `handoff`
- THEN `tasks.md` and implementation verify Core+CLI TDD before Desktop and WebAssembly, run E2E/`just gate`, update docs, and verify `scripts/build-wiki` + `scripts/test-build-wiki`
