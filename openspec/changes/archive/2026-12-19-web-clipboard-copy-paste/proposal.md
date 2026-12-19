# Proposal: WebAssembly Browser Clipboard Image Copy and Paste

## Why

GitHub issue `#114` requires enabling image copy, cut, and paste between the OS clipboard and the Crust WebAssembly web app (`https://crust.run`), replacing the `NoopClipboard` fallback on `wasm32` so browser users get parity with desktop `#5` while keeping all image processing 100% client-side.

## What Changes

- Expose shared cross-target clipboard PNG helpers in `crates/crust-app/src/clipboard.rs` (`decode_bounded_clipboard_png` enforcing `32 MiB` encoded PNG, `64 MiB` RGBA8, and `1..=16384` bounds; `encode_clipboard_png` encoding `SelectionBuffer` to RGBA8 PNG bytes), reused by native `read_bounded_png`.
- Add platform-neutral web clipboard orchestration in `crates/crust-app/src/state/web_clipboard.rs` (with minimal wiring in `state.rs` and `state/clipboard.rs`): `WebClipboardIntent` (`WritePng(Vec<u8>)`, `ReadImage`), FIFO queue, and completion handlers (`finish_web_clipboard_paste_bytes`, `finish_web_clipboard_paste_empty`, `finish_web_clipboard_paste_error`, `finish_web_clipboard_copy_ok`, `finish_web_clipboard_copy_error`). Extract `place_pasted_patch` so desktop and WebAssembly share identical auto-expand, `secondary_color` fill, single-undo commit, and `Escape` restore behavior.
- Add `crates/crust-app/src/web_clipboard.rs` (`#[cfg(target_arch = "wasm32")]`, `#[wasm_bindgen(inline_js = ...)]` mirroring `web_io.rs`, zero new crates) handling browser `paste` events (`ClipboardEvent.clipboardData`), `navigator.clipboard.read()` for explicit paste, and `navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })])` for copy/cut, with client-side transcoding of non-PNG `image/*` blobs and graceful fallback to the in-app clipboard.
- Wire `WebClipboardBridge` into `PaintApp` (`crates/crust-app/src/app.rs`, `#[cfg(target_arch = "wasm32")]`), suppressing image paste while modals or text inputs are active.
- Keep `web/index.html` free of inline `<script>` tags, preserve strict CSP (`connect-src 'self'`), and make zero outbound network calls.

Out of scope: changing `crust-core` APIs, adding Rust dependencies or `deny.toml` changes, modifying `crust-cli` / `openapi/crust-api.yaml` / `crust-mcp`, or removing the `File -> Quit` desktop-only exception on `wasm32`.

## Cross-Spec Impact

- `paint-ui`: updates `## Surface Parity` to remove the `OS image clipboard falls back to NoopClipboard` exception on `wasm32`, and adds `Requirement: WebAssembly Browser Clipboard Image Copy and Paste` (preserving `Requirement: System Clipboard Image Copy and Paste` and all of its scenarios verbatim).
- `png-io`: updates `## Surface Parity` to document the shared bounded desktop/browser clipboard PNG path (`decode_bounded_clipboard_png` over `Canvas::from_png_bytes_budgeted`, `encode_clipboard_png`, and clipboard limits `16_384` / `32 MiB` PNG / `64 MiB` RGBA8) without modifying ordinary file-decoding semantics.
- All other specs (`canvas-core`, `crust-api`, `crust-cli`, `crust-mcp`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- Desktop GUI (`crust-app`): continues using `ArboardClipboard` / bounded `wl-paste` for synchronous OS clipboard image `Copy`, `Cut`, and `Paste` via `ImageClipboard`, sharing `decode_bounded_clipboard_png` and `place_pasted_patch` with `wasm32`.
- WebAssembly (`wasm32`): bridges `Copy`, `Cut`, and `Paste` to the browser OS clipboard using `paste` events, `navigator.clipboard.read()`, and `navigator.clipboard.write()` (`image/png`) with client-side bounded PNG decode/encode and graceful in-app clipboard fallback, preserving zero outbound network calls and strict CSP (`connect-src 'self'`).
- CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`): `gui-only:` OS/browser clipboard integration belongs strictly to interactive GUI surfaces and has no CLI, OpenAPI, or MCP counterpart.
