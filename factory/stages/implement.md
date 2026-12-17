# Stage: Implement

Implement the assigned work item in the controller's disposable checkout.

## Rules
- Spec-first rule: never write or modify implementation code before the corresponding OpenSpec capability spec or active change delta exists and passes `scripts/check-spec-first cross-specs`.
- The controller has verified `scripts/factory-intake <change-name>` before
  launch. Read the admitted artifacts before writing implementation code.
- Follow the approved OpenSpec change artifacts (`openspec/changes/`), living
  capabilities (`openspec/specs/`), `openapi/crust-api.yaml`, `docs/specs/`, and
  work-item criteria across Desktop GUI (`crust-app`), CLI (`crust-cli`), and
  MCP (`crust-mcp` backed by `crust-cli`).
- Obey `Cargo.lints.toml` strictly (`unsafe_code = "forbid"`, no `unwrap`,
  `expect`, `panic`, `todo`, `dbg!`, `println!`, `eprintln!`, or unchecked
  indexing/slicing `[i]` in non-test code; document every public item).
- Write thorough unit/integration tests so `scripts/in-container just gate`
  passes with zero warnings and >=90% line coverage.
- Complete each implemented task in the assigned change's `tasks.md`.
- Return the exact assigned head and modified files in `<checkout>/.factory/result.json`.
  The controller adopts files, commits with its configured Git identity, and
  runs the full gate. A worker exit or a claimed gate result cannot advance a stage.
