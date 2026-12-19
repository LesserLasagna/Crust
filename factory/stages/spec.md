# Stage: Spec

Produce an OpenSpec change proposal under `openspec/changes/<change-name>/`
before implementation begins. Keep factory behavior requirements and
change-specific design in that change directory. Add supplementary Rust API
detail in `docs/specs/` when the change modifies a public Rust API.

## Requirements
- Enforce **spec-first**: every feature or behavioral change begins in this stage before any implementation code is written.
- Include a non-empty `## Cross-Spec Impact` section in `proposal.md` or `design.md` documenting how the change relates to and stays compatible with all existing `openspec/specs/*/spec.md` capabilities.
- Include a non-empty `## Surface Parity` section in `proposal.md` or `design.md` mapping **Desktop GUI** (`crust-app`), **WebAssembly** (`wasm32`), and **CLI / OpenAPI / MCP** (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`, where MCP delegates to CLI), or an explicit `gui-only:` / `web-only:` / `desktop-only:` / `cli-only:` / `api-only:` / `mcp-only:` / `internal-only:` justification.
- Structure `tasks.md` along the 7-step delivery order: Spec-first -> Core+CLI TDD -> Desktop TDD -> WebAssembly TDD/build -> E2E & `just gate` -> Docs -> Auto-Wiki (`scripts/build-wiki`), skipping only surfaces covered by an explicit exception.
- Ensure no `### Requirement:` title collides across capabilities and no `MODIFIED`/`REMOVED` delta references a missing base requirement (`scripts/check-spec-first cross-specs --change <change-name>`).
- Author `proposal.md`, delta `specs/<capability>/spec.md`, `design.md`, and `tasks.md` following `openspec/config.yaml`.
- Include `.openspec.yaml` and the assigned work-item with exact issue/branch identity and nonterminal `spec` status.
- Use `### Requirement: <name>` (`SHALL`/`MUST`, <= 500 characters) and `#### Scenario: <name>` (`GIVEN`/`WHEN`/`THEN`) in every spec file.
- Define exact public types, error variants, edge cases, and test plans that maintain the >=90% line-coverage floor in `just gate`.
- Admission gate: must pass `scripts/factory-intake <change-name>` (which runs cross-spec consistency checks and `openspec validate --strict`) before `implement` may begin.

Return the exact artifact list and assigned identity in `<checkout>/.factory/result.json`.
The controller runs admission after adoption; the worker does not advance labels.
