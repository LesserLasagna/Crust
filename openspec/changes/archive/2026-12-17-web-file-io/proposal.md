# Proposal: WebAssembly Browser File Open, Save, Save As, and Drag-and-Drop

## Why

GitHub issue `#86` requires transposing Crust's local filesystem `Open`, `Save`, `Save As`, top-bar Save status click, and `ConfirmUnsaved` workflows onto browser-native WebAssembly APIs so users on `crust.lesserlasagna.com` can open local PNG files (via picker or drag-and-drop) and save/download edited artwork without OS path assumptions.

## What Changes

- Isolate pure-Rust cross-platform file orchestration (`WebFileIntent`, filename normalization, in-memory `open_png_bytes`, dropped PNG handling, `encode_png_for_save`, `finish_external_save`, and deferred `ConfirmUnsaved` continuation) in `crates/crust-app/src/state.rs` and `crates/crust-app/src/state/persistence.rs`.
- Add `crates/crust-app/src/web_io.rs` (`#[cfg(target_arch = "wasm32")]`, `#[wasm_bindgen(inline_js = ...)]` with zero new crates) wrapping `showOpenFilePicker` + `<input type="file" accept="image/png">` fallback, `showSaveFilePicker` with a retained file handle and `<a download>` Blob fallback, and the `beforeunload` unsaved-changes guard.
- Re-enable `File -> Open...`, `Save`, `Save As...`, `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S`, top-bar Save status button, canvas drag-and-drop PNG loading, and `Save` / `Discard` / `Cancel` modal prompts on `wasm32` in `app.rs`, `app/chrome.rs`, and `web/index.html`.
- Keep all canvas state, pixel encoding/decoding, and file bytes 100% local inside the browser sandbox (zero server uploads).

## Cross-Spec Impact

- `paint-ui`: updates `## Surface Parity` and adds `Requirement: WebAssembly Browser File Open, Save, and Drag-and-Drop`.
- `png-io`: adds `## Surface Parity` documenting identical `from_png_bytes` / `to_png_bytes` semantics across desktop, WebAssembly, and CLI/OpenAPI/MCP.
- All other specs (`canvas-core`, `crust-api`, `crust-cli`, `crust-mcp`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- Desktop/Web GUI: Desktop continues using native OS paths (`OpenPath` / `SaveAsPath`); WebAssembly uses browser pickers, retained File System Access handles / Blob downloads, drag-and-drop bytes, `ConfirmUnsaved`, and `beforeunload` while preserving identical `crust-core` PNG validation and dirty-state tracking.
- CLI/OpenAPI/MCP: `crust-cli`, `openapi/crust-api.yaml`, and `crust-mcp` operate on local filesystem paths cleanly without browser picker dependencies.
