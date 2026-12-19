# Tasks: crust-mcp

- [x] Add `crates/crust-mcp` to `Cargo.toml` and `Cargo.lock` using only workspace dependencies (`serde_json`)
- [x] Implement bounded direct-argv `crust-cli` runner (`crates/crust-mcp/src/runner.rs`) with timeout enforcement
- [x] Implement typed MCP tool schemas and CLI argv builders (`crates/crust-mcp/src/tools.rs`)
- [x] Implement JSON-RPC 2.0 stdio lifecycle, resources, and prompts (`crates/crust-mcp/src/protocol.rs`)
- [x] Add server flag parsing, stdio binary entrypoint, and offline protocol/runner unit tests (`lib.rs`, `main.rs`, `tests.rs`)
