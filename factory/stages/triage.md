# Stage: Triage

Inspect the incoming work item (`factory/work-items/WI-*.md`), current living
capabilities in `openspec/specs/`, and repository state (`Cargo.toml`,
`deny.toml`, existing crates).

## Outputs
- Affected crates (`crust-core`, `crust-app`, `crust-cli`, `crust-mcp`), `openapi/crust-api.yaml`, and OpenSpec capabilities.
- External crate dependencies needed (if any) and their license compatibility
  against `deny.toml`.
- Key risks (e.g., `Cargo.lints.toml` strictness, headless coverage floor,
  C-library avoidance inside `rust-devcontainer`).
- Assigned OpenSpec change slug; always routes to `spec` (no work item may
  bypass `spec` directly into `implement`).
