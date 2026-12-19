# Proposal: Full-Fledged crust-mcp Server Backed by crust-cli

## Why

GitHub issue `#68` delivers `crates/crust-mcp`, a Model Context Protocol (MCP) JSON-RPC 2.0 stdio server that exposes Crust's full canvas, drawing, selection, transform, history, zoom, resource, prompt, metadata, and explicit update-check capabilities strictly through `crust-cli --json`.

## What Changes

- Add `crates/crust-mcp` (`[lib]` + `[[bin]] name = "crust-mcp"`) to `[workspace].members` using only `serde_json` from `[workspace.dependencies]` (zero new third-party dependencies).
- Implement bounded direct-argv `crust-cli` subprocess execution (`runner.rs`) with zero shell interpolation, capped stdout/stderr drain threads, explicit timeout kill-and-reap, and optional global default flags (`--file`, `--session`, `--url`, `--token`).
- Implement full MCP tool schemas and argument-to-argv translation (`tools.rs`) covering `health`, `state_get`, `crust_get_meta`, `crust_check_updates`, `canvas_*`, `draw_*`, `selection_*`, `transform_apply`, `history_*`, and `view_zoom`.
- Implement line-delimited JSON-RPC 2.0 stdio protocol dispatch (`protocol.rs`) for `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`, `resources/list`, `resources/read` (`crust://state`, `crust://canvas.png`, `crust://openapi.yaml`), and `prompts/list`, `prompts/get`.

## Cross-Spec Impact

- `crust-mcp`: fulfills every requirement in `openspec/specs/crust-mcp/spec.md`.
- `crust-cli`: delegates all tool calls, resources, metadata, and update checks through `crust-cli --json` subcommands.
- `crust-api`: indirectly drives live `crust-app` sessions when targeting a running GUI via `crust-cli`, while also supporting offline `--file <path.png>` workflows.

## Surface Parity

- Desktop GUI: live `crust-app` desktop canvases can be inspected and mutated in real time from MCP clients via `crust-cli` and `crust-api`.
- CLI/OpenAPI/MCP: `crates/crust-mcp` provides full 1:1 MCP tool, resource, and prompt parity strictly backed by `crust-cli --json`.
