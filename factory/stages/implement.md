# Stage: Implement

Implement the work item on a dedicated feature branch created from `main`.

## Rules
- Spec-first rule: never write or modify implementation code before the corresponding OpenSpec capability spec or active change delta exists and passes `scripts/check-spec-first cross-specs`.
- Admission check: verify `scripts/factory-intake <change-name>` passes before
  writing implementation code; never implement an unvalidated work item.
- Follow the approved OpenSpec change artifacts (`openspec/changes/`), living
  capabilities (`openspec/specs/`), `openapi/crust-api.yaml`, `docs/specs/`, and
  work-item criteria across Desktop GUI (`crust-app`), CLI (`crust-cli`), and
  MCP (`crust-mcp` backed by `crust-cli`).
- Obey `Cargo.lints.toml` strictly (`unsafe_code = "forbid"`, no `unwrap`,
  `expect`, `panic`, `todo`, `dbg!`, `println!`, `eprintln!`, or unchecked
  indexing/slicing `[i]` in non-test code; document every public item).
- Write thorough unit/integration tests so `scripts/in-container just gate`
  passes with zero warnings and >=90% line coverage.
- Commit atomically using Conventional Commits (`type(scope): subject`) with
  NO AI attribution trailers.
- Report the branch name, commit SHA, modified files, and full gate output.
