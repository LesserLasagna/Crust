# Stage: Triage

Inspect the assigned issue in `<checkout>/.factory/context.json`, any existing matching
work item (`factory/work-items/WI-*.md`), current living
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

Write only `<checkout>/.factory/triage.json` with the exact assigned repository, issue,
slug, work-item, areas, dependencies, and risks. A dependency requiring approval
is a blocker. The controller verifies scope and owns stage transitions.
