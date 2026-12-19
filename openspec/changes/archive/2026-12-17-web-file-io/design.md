# Design: WebAssembly Browser File I/O Bridge

## Overview

- Place the entire browser file workflow state machine in cross-platform pure Rust (`PaintAppState`, `PendingAction::OpenDropped`, `WebFileIntent`, `persistence.rs`) compiled on both native desktop and `wasm32-unknown-unknown` so unit tests in `just gate` verify every transition natively without needing a headless browser.
- Implement the browser JavaScript boundary in `crates/crust-app/src/web_io.rs` using `#[wasm_bindgen(inline_js = ...)]` (zero new dependencies in `Cargo.toml` / `Cargo.lock`), and copy `wasm-bindgen`'s `snippets/` directory in `scripts/build-wasm` when present so the self-hosted ES module snippets ship alongside `crust_app.js`. Dispatch async File System Access API (`showOpenFilePicker` / `showSaveFilePicker`) and DOM fallbacks (`<input type="file">`, `<a download>` Blob) via `wasm_bindgen_futures::spawn_local` + `std::sync::mpsc` + `ctx.request_repaint()`.
- Retain the active `FileSystemFileHandle` inside the JS bridge across `Save` calls and clear it via `WebFileIntent::ClearRetainedHandle` on `New` canvas, drag-and-drop Open, or non-handle Open so stale handles cannot be overwritten accidentally.
- Prevent browser `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` default handlers in `web/index.html` and install a `beforeunload` listener synced with `canvas.is_dirty()`.

## Cross-Spec Impact

- Extends `paint-ui` (`WebAssembly Browser File Open, Save, and Drag-and-Drop`) and `png-io` (`## Surface Parity`); leaves `crust-cli`, `crust-mcp`, `crust-api`, and `release-observability` contracts intact.

## Surface Parity

- Desktop/Web GUI: unified `PaintAppState` semantics (`ConfirmUnsaved`, `active_path` display basename, `is_dirty()`, PNG error reporting) across desktop path modals and browser pickers/downloads.
- CLI/OpenAPI/MCP: unchanged local filesystem path commands (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`).
