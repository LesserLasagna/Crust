# Proposal: WebAssembly Save `<a download>` Fallback on `showSaveFilePicker` Failure

## Why

GitHub issue `#192` reports that on WebAssembly (`wasm32`), `File -> Save` / `Save As...` can fail when `window.showSaveFilePicker` throws or rejects (for example, `InvalidStateError` / `"File picker already active"`, iframe/webview restrictions, or partial browser support) instead of automatically falling back to an `<a download>` Blob download. Users need `Save` and `Save As...` to reliably export a PNG whenever `showSaveFilePicker` is unavailable or fails for any reason other than explicit user cancellation (`AbortError`).

## What Changes

- **`crust-app` (`paint-ui`)**:
  - Update `crates/crust-app/src/web_io.rs` so `SaveAsPicker` (and `SaveInPlace` if the retained handle write fails) falls back automatically to `<a download="<filename>.png">` Blob download when `showSaveFilePicker` is unavailable or throws/rejects with a non-`AbortError` error (such as `InvalidStateError` or `"File picker already active"`).
  - Explicit user cancellation (`AbortError`) remains a clean cancel without triggering a download or clearing `is_dirty()`.
  - Successful download fallback updates `finish_external_save` cleanly (clearing `is_dirty()`, updating `active_path`/`status_message`, and advancing any `ConfirmUnsaved` pending action).
  - Add unit tests in `crates/crust-app/src/state/tests/web_io.rs` and `web_io.rs` verifying fallback behavior on non-`AbortError` failures vs `AbortError` cancellation.
- **`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp` (`crust-cli`, `crust-api`, `crust-mcp`)**:
  - Verify `crust-cli canvas save` / `canvas png`, `POST /v1/canvas/save` / `GET /v1/canvas/png`, and `crust-mcp` `canvas_save` / `canvas_png` parity remains intact.

Out of scope: changing Desktop native `SaveAsPath` modal behavior or altering `openapi/crust-api.yaml` schemas.

## Cross-Spec Impact

- `paint-ui`: modifies `WebAssembly Browser File Open, Save, and Drag-and-Drop` (retaining all existing scenarios) to specify automatic `<a download>` Blob fallback when `showSaveFilePicker` is unavailable or throws/rejects with any non-`AbortError` error.
- `crust-cli`, `crust-api`, `crust-mcp`: unchanged contracts; parity tests verify `canvas save` / `canvas png` remain intact.
- All other specs (`canvas-core`, `png-io`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- **Desktop GUI (`crust-app`)**: Native `Save` / `SaveAsPath` filesystem save dialog unchanged.
- **WebAssembly (`wasm32`)**: `showSaveFilePicker` with automatic `<a download>` Blob fallback on unavailability or non-`AbortError` failures, clearing `is_dirty()` and updating status bar cleanly.
- **CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)**: `crust-cli canvas save` / `canvas png`, `POST /v1/canvas/save` / `GET /v1/canvas/png`, and `crust-mcp` `canvas_save` / `canvas_png` parity verified.
