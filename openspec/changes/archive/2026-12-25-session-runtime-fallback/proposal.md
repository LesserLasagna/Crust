# Proposal: Fallback `session.json` Path When `XDG_RUNTIME_DIR` Is Unset

## Why

GitHub issue `#195` reports that in headless, remote, or container Linux environments where `XDG_RUNTIME_DIR` is unset, `crust-app` starts `crust-api` without publishing `session.json` and `crust-cli` / `crust-mcp` fail auto-discovery unless `--url`/`--token` or `--session` are passed manually. Users need `crust-app`, `crust-cli`, and `crust-mcp` to auto-discover the live session via a deterministic, owner-restricted per-user fallback directory when `XDG_RUNTIME_DIR` is unset.

## What Changes

- **`crust-app` (`crust-api`)**:
  - When `XDG_RUNTIME_DIR` is unset or empty on Unix, fall back in `crates/crust-app/src/api/mod.rs` to `/tmp/crust-runtime-<uid>/crust/session.json` where `<uid>` is resolved without `unsafe` via `std::fs::metadata("/proc/self").uid()` (failing closed if `/proc/self` cannot be read).
  - Enforce the same symlink refusal, owner-UID check, and `0700` directory / `0600` file permissions on the fallback directory and `session.json`.
- **`crust-cli` & `crust-mcp` (`crust-cli`, `crust-mcp`)**:
  - Mirror the exact same `/tmp/crust-runtime-<uid>/crust/session.json` fallback in `crates/crust-cli/src/live.rs` when `XDG_RUNTIME_DIR` is unset, preserving all existing symlink, ownership, `0700`/`0600`, and 64 KiB trust checks so `crust-cli health` and `crust-mcp` auto-discover a running `crust` desktop instance without `--url` or `--token`.
  - Add TDD unit/integration tests in `crates/crust-app/src/api/tests.rs`, `crates/crust-cli/src/tests.rs`, and `crates/crust-mcp/src/tests.rs`.

Out of scope: changing `wasm32` (no loopback HTTP server or `session.json`), introducing `unsafe` code (`unsafe_code = "forbid"`), or altering OpenAPI routes/schemas.

## Cross-Spec Impact

- `crust-api`: modifies `Loopback OpenAPI Server and Session Discovery` (retaining all existing scenarios) to specify the `/tmp/crust-runtime-<uid>/crust/session.json` fallback when `XDG_RUNTIME_DIR` is unset.
- `crust-cli`: modifies `Live Session and Headless File Execution Modes` (retaining all existing scenarios) to specify auto-discovery of `/tmp/crust-runtime-<uid>/crust/session.json` when `XDG_RUNTIME_DIR` is unset, with identical trust checks.
- `crust-mcp`: unchanged contract; delegates live session discovery through `crust-cli` and benefits automatically (`crust_mcp` parity tests verify).
- All other specs (`canvas-core`, `png-io`, `paint-ui`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- **Desktop GUI (`crust-app`)**: `desktop-only:` writes `session.json` (`0600`) under `/tmp/crust-runtime-<uid>/crust/session.json` (`0700`) when `XDG_RUNTIME_DIR` is unset on Linux/Unix.
- **WebAssembly (`wasm32`)**: `desktop-only:` / `cli-only:` browser builds run 100% client-side with no loopback HTTP server and no `session.json`.
- **CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)**: `cli-only:` `crust-cli` and `crust-mcp` auto-discover `/tmp/crust-runtime-<uid>/crust/session.json` when `XDG_RUNTIME_DIR` is unset, enforcing identical symlink, ownership, and `0700`/`0600` trust checks.
