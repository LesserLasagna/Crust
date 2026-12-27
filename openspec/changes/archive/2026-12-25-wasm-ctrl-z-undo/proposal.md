# Proposal: Ensure `Ctrl+Z` / `Ctrl+Y` Undo/Redo Shortcut Reliability on WebAssembly

## Why

GitHub issue `#194` reports that `Ctrl+Z` (and `Ctrl+Y` / `Ctrl+Shift+Z`) can fail to trigger Undo/Redo on WebAssembly (`wasm32`) in states where the Undo/Redo UI button works (for example, after `Delete Selection` or when non-text UI widgets hold focus). Users expect keyboard `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` to behave identically to clicking Undo/Redo whenever no modal or text-input draft is capturing text editing.

## What Changes

- **`crust-app` (`paint-ui`)**:
  - Diagnose and fix `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` keyboard shortcut dispatch in `crates/crust-app/` (`app.rs` / `state/commands.rs`) so Undo/Redo shortcuts work reliably on Desktop and `wasm32` whenever no modal or text-input field is capturing text editing (including after `Delete Selection` and across non-text widget focus).
  - Add `egui_kittest` regression tests in `crates/crust-app/` verifying `Ctrl+Z` and `Ctrl+Y` / `Ctrl+Shift+Z` after `Delete Selection` and tool edits match the Undo/Redo buttons.
- **`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp` (`crust-cli`, `crust-api`, `crust-mcp`)**:
  - Verify `crust-cli history undo` / `history redo`, `POST /v1/history/undo` / `POST /v1/history/redo`, and `crust-mcp` `history_undo` / `history_redo` parity tests remain green.

Out of scope: changing modal suppression rules (`Ctrl+Z` remains ignored while a modal is open) or altering `History` snapshot semantics.

## Cross-Spec Impact

- `paint-ui`: modifies `Keyboard Shortcuts with Modal Input Suppression` (retaining its existing scenario) to specify reliable `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` undo/redo parity with the Undo/Redo buttons across Desktop and `wasm32` (including after `Delete Selection`).
- `crust-cli`, `crust-api`, `crust-mcp`: unchanged contracts; parity tests verify `history undo` / `history redo`.
- All other specs (`canvas-core`, `png-io`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- **Desktop GUI (`crust-app`)**: `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` reliably trigger Undo/Redo after `Delete Selection` and tool commits, matching the Undo/Redo buttons.
- **WebAssembly (`wasm32`)**: Browser keyboard event handling forwards `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` cleanly without being swallowed by non-text focus or stale widget state.
- **CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)**: `crust-cli history undo`/`redo`, `POST /v1/history/undo`/`redo`, and `crust-mcp` `history_undo`/`history_redo` parity verified.
