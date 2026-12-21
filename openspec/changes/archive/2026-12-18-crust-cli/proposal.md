# Proposal: Full-Coverage crust-cli Crate

## Why

GitHub issue `#67` delivers the standalone `crust-cli` crate (`crates/crust-cli`) following the embedded `crust-api` server (`#66`) so scripts, automation, and `crust-mcp` (`#68`) can control live Crust desktop sessions over OpenAPI HTTP/JSON or edit PNG files headlessly via `crust-core`.

## What Changes

- Add `crates/crust-cli` as a workspace member (`Cargo.toml`, `Cargo.lock`) with zero new third-party dependencies (`crust-core`, `serde_json`, `ureq`).
- Implement a zero-dependency argument parser (`cli.rs`) supporting global flags (`--json`, `--file <path>`, `--session <path>`, `--url <url>`, `--token <token>`, `-h`/`--help`) and the full command tree (`health`, `state`, `version`, `update check`, `openapi`, `canvas`, `draw`, `select`, `transform`, `history`, `view zoom`).
- Implement live OpenAPI client execution (`live.rs`) over `$XDG_RUNTIME_DIR/crust/session.json` (or explicit `--session` / `--url` + `--token`), plus explicit on-demand `update check` and offline `version` / `openapi`.
- Implement headless `--file <path.png>` PNG editing (`headless.rs`) directly over `crust-core` without a display server.

## Cross-Spec Impact

- `crust-cli`: delivers the runnable CLI binary and library crate implementing every requirement in `openspec/specs/crust-cli/spec.md` (`health`, `state`, `version`, `update check`, `openapi`, `canvas`, `draw`, `select`, `transform`, `history`, `view zoom`).
- `crust-api`: consumes all 29 HTTP routes of `openapi/crust-api.yaml` (`GET /openapi.yaml`, `/v1/*`).
- `crust-mcp`: prepares direct command-line JSON delegation (`--json`) for `#68`.

## Surface Parity

- Desktop GUI: `crust-app` remains unchanged and exposes matching operations interactively and through its embedded loopback OpenAPI server.
- CLI/OpenAPI/MCP: `crates/crust-cli` implements full scriptable parity over both `crust-api` (live desktop session) and `crust-core` (headless `--file`), providing the CLI layer `crust-mcp` (`#68`) delegates through.
