# factory-pipeline Delta Specification

## RENAMED Requirements

- FROM: `### Requirement: Dual-Surface Feature Parity Enforcement`
- TO: `### Requirement: Tri-Surface Feature Parity Enforcement`

## MODIFIED Requirements

### Requirement: Tri-Surface Feature Parity Enforcement
Active OpenSpec changes SHALL define valid `## Surface Parity` covering Desktop GUI (`crust-app`), WebAssembly (`wasm32`), and CLI/OpenAPI/MCP (`crust-cli`/`crust-api`/`crust-mcp`)—or a justified `gui-only:`/`web-only:`/`desktop-only:`/`cli-only:`/`api-only:`/`mcp-only:`/`internal-only:` exception. Direct living-spec edits keep legacy two-surface compatibility until migrated.

#### Scenario: Active change omitting Surface Parity fails validation
- GIVEN an active OpenSpec change under `openspec/changes/<slug>/` lacking a valid tri-surface or justified `## Surface Parity` section
- WHEN `scripts/check-spec-first cross-specs --change <slug>` or `scripts/factory-intake <slug>` runs
- THEN validation reports the missing or incomplete `## Surface Parity` section on stderr and exits `1`

## ADDED Requirements

### Requirement: Ordered Core+CLI-First Delivery Progression
Behavioral work items SHALL follow the 7-step order by default: Spec-first, Core+CLI TDD (`crust-core`/`crust-cli`/`openapi`/`crust-mcp`), Desktop TDD (`egui_kittest`), WebAssembly TDD/build (`PaintAppState`, `scripts/build-wasm`, `scripts/test-deploy-web`), E2E and `just gate`, Docs, and Auto-Wiki (`scripts/build-wiki`), skipping only surfaces with justified `## Surface Parity` exceptions.

#### Scenario: Work item follows ordered Core+CLI-first steps
- GIVEN a behavioral work item touching shared canvas or document logic
- WHEN it progresses through `triage`, `spec`, `implement`, `score`, and `handoff`
- THEN `tasks.md` and implementation verify Core+CLI TDD before Desktop and WebAssembly, run E2E/`just gate`, update docs, and verify `scripts/build-wiki` + `scripts/test-build-wiki`
