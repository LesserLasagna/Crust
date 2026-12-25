# Proposal: Document Cache Volume Hygiene and Board Audit Commands

## Why

`docs/automation.md` documents factory prerequisites, readiness checks, execution, delivery, and validation, but does not yet surface the operator commands for inspecting and cleaning unused per-run factory cache volumes or auditing Project #4 built-in workflows and repository issue label taxonomy. Documenting these commands directly under `## Prerequisites` in `docs/automation.md` gives maintainers a single operational reference alongside `scripts/factory-readiness`.

## What Changes

- Add a concise `### Cache volume hygiene and board audits` subsection under `## Prerequisites` in `docs/automation.md` documenting:
  1. Checking and cleaning unused per-run factory cache volumes with `scripts/factory-volumes list` and `scripts/factory-volumes cleanup`, referencing the `orphaned-volumes` offline readiness check.
  2. Verifying Project #4 built-in workflows and repository issue label taxonomy with `scripts/feature-pipeline audit-project` and `scripts/feature-pipeline audit-labels --all --state all`.
- Use exact existing repository paths (`scripts/factory-volumes`, `scripts/feature-pipeline`) so `cargo xtask check`, `typos`, `editorconfig-checker`, and `scripts/in-container just gate` pass cleanly.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `factory-pipeline`: Adds documentation coverage requirements for cache volume hygiene and board audit commands in `docs/automation.md`.

## Impact

- Documentation: `docs/automation.md`.
- Affected crates: None (`crust-core`, `crust-app`, `crust-cli`, `crust-mcp`, and `crates/xtask` are unchanged).
- WebAssembly assets (`wasm32`) and OpenAPI contract (`openapi/crust-api.yaml`): unchanged.
- Dependencies and `deny.toml` license impact: None; `Cargo.toml`, `Cargo.lock`, `deny.toml`, and factory governance/control files remain untouched.
- Out of scope: Any change to the minimal Paint feature set, runtime scripts (`scripts/factory-volumes`, `scripts/feature-pipeline`, `scripts/factory-readiness`), CI workflows, or container images.

## Cross-Spec Impact

- `factory-pipeline`: Adds a unique requirement (`Factory Operations Cache Hygiene and Board Audit Documentation`) compatible with existing `Repository Issue Label Taxonomy Policy`, `Project Board Auto-Add Workflow Audit`, and `Project Board Settings Runbook` requirements in `openspec/specs/factory-pipeline/spec.md`, as well as concurrent active change `harden-factory-autonomy` (`factory-pipeline` and `factory-readiness`, including `Orphaned Factory Volume Hygiene`).
- All other living capability specs (`alerting`, `canvas-core`, `code-review`, `crust-api`, `crust-cli`, `crust-mcp`, `error-insight`, `paint-ui`, `png-io`, `product-analytics`, `quality-gate`, `release-observability`, `telemetry`): unchanged and unaffected.

## Surface Parity

- internal-only: documentation-only factory operations update to `docs/automation.md`; no changes to Desktop GUI (`crust-app`), WebAssembly (`wasm32`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`).
