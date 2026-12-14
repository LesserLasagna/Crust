# Stage: Triage

Inspect the incoming work item (`factory/work-items/WI-*.md`) and current
repository state (`Cargo.toml`, `deny.toml`, existing crates).

## Outputs
- Affected crates (`crust-core`, `crust-app`, or both).
- External crate dependencies needed (if any) and their license compatibility
  against `deny.toml`.
- Key risks (e.g., `Cargo.lints.toml` strictness, headless coverage floor,
  C-library avoidance inside `rust-devcontainer`).
- Routing recommendation: `spec` or `implement`.
