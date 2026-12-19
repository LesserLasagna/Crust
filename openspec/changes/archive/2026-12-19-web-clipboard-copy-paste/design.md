# Design: WebAssembly Browser Clipboard Image Copy and Paste

## Architecture

Keep all state transitions, validation, and undo semantics testable on the native host inside `PaintAppState`, and keep browser JS interop isolated inside a thin `wasm32`-only bridge mirroring `crates/crust-app/src/web_io.rs`. No `unsafe` code, no new dependencies, and no `crust-core` API changes are required.

```text
Desktop (not wasm32)                 WebAssembly (wasm32)
ArboardClipboard / wl-paste          WebClipboardBridge (inline_js)
  | read_bounded_png                   | window paste event / clipboard.read() / clipboard.write()
  v                                    v
decode_bounded_clipboard_png <---+   WebClipboardEvent (mpsc channel + request_repaint)
encode_clipboard_png         <---+     |
  |                                    v
  +-------> PaintAppState::place_pasted_patch / copy_to_clipboards <-------+
            (WebClipboardIntent queue drained by PaintApp::pump_web_clipboard)
```

## Shared Clipboard PNG Helpers (`crates/crust-app/src/clipboard.rs`)

Expose cross-target (remove `#[cfg(not(target_arch = "wasm32"))]`) helpers alongside existing `MAX_CLIPBOARD_DIM` (`16_384`), `MAX_CANVAS_RGBA_BYTES` (`64 MiB`), `MAX_CLIPBOARD_PNG_BYTES` (`32 MiB`), and `validate_canvas_budget`:

- `pub fn decode_bounded_clipboard_png(bytes: &[u8]) -> Result<SelectionBuffer, String>`:
  - Rejects empty slices (`"clipboard PNG stream is empty"`).
  - Rejects `bytes.len() > MAX_CLIPBOARD_PNG_BYTES` (`"clipboard image stream exceeds size limit"`).
  - Decodes via `Canvas::from_png_bytes_budgeted(bytes, MAX_CANVAS_RGBA_BYTES)`.
  - Verifies `1..=MAX_CLIPBOARD_DIM` for width and height.
  - Extracts the full rectangle as a `SelectionBuffer`.
  - Native `read_bounded_png` continues to read through `read_limited_bytes(reader, max_bytes)` and then delegates decoding to `decode_bounded_clipboard_png(&bytes)`.
- `pub fn encode_clipboard_png(image: &SelectionBuffer) -> Result<Vec<u8>, String>`:
  - Builds `Canvas::from_rgba(image.width(), image.height(), image.as_rgba().to_vec())`.
  - Encodes via `Canvas::to_png_bytes()`, mapping errors to `String`.

## State Machine (`crates/crust-app/src/state/web_clipboard.rs`)

Compiled unconditionally (with `#[cfg_attr(all(not(target_arch = "wasm32"), not(test)), expect(dead_code, reason = "..."))]`, matching `state/persistence.rs`) so native unit tests verify every transition.

- `pub(crate) enum WebClipboardIntent`:
  - `WritePng(Vec<u8>)` — write an `image/png` `ClipboardItem` to `navigator.clipboard.write()`.
  - `ReadImage` — read image data via `navigator.clipboard.read()`.
- Storage on `PaintAppState`:
  - `pending_web_clipboard_intents: VecDeque<WebClipboardIntent>` (FIFO so back-to-back copy/paste intents are never dropped).
  - `pub(crate) fn take_web_clipboard_intent(&mut self) -> Option<WebClipboardIntent>` pops the front intent.
- Copy / Cut behavior on `wasm32`:
  - `copy_to_clipboards` populates `self.clipboard = Some(copied.clone())` immediately.
  - Calls `encode_clipboard_png(&copied)`.
    - On `Ok(png)`: enqueues `WebClipboardIntent::WritePng(png)`, sets `clipboard_sync = ClipboardSync::Synced`, sets status `"Copied selection"` / `"Copied canvas"`, returns `true`.
    - On `Err(_)`: sets `clipboard_sync = ClipboardSync::LocalOnly`, sets status `format!("{status} (in-app only)")`, returns `false`.
  - `cut_selection` calls `copy_to_clipboards` and `delete_selection`, setting `"Cut selection"` (or `"Cut selection (in-app only)"` when encoding fails).
- Paste placement helper (`state/clipboard.rs`):
  - Extract `place_pasted_patch(&mut self, patch: SelectionBuffer, at: Option<Point>) -> Result<(), String>` from `paste_selection_checked`:
    - Validates projected canvas dimensions with `validate_canvas_budget(projected_w, projected_h, self.max_texture_side)`.
    - Commits any open text entry, cancels active stroke, commits any prior floating selection.
    - Expands canvas with `self.secondary_color` when `patch` exceeds canvas bounds, capturing `origin_snapshot = Some(before)`.
    - Switches to `Tool::Select`, sets floating selection at `origin` (default `(0, 0)`), marks `texture_dirty = true`, sets status `"Pasted selection"`.
    - Committing produces a single undoable snapshot; `Escape` restores `origin_snapshot` (pre-paste dimensions and pixels).
- Paste initiation on `wasm32`:
  - `paste_selection` enqueues `WebClipboardIntent::ReadImage` instead of synchronously calling `NoopClipboard`.
- Completion handlers on `PaintAppState`:
  - `finish_web_clipboard_paste_bytes(&mut self, bytes: &[u8]) -> Result<(), String>`: calls `decode_bounded_clipboard_png(bytes)`. On `Err(msg)`, sets `self.status_message = format!("Paste failed: {msg}")` and leaves canvas, selection, history, and dirty flag untouched. On `Ok(patch)`, stores `self.clipboard = Some(patch.clone())`, sets `clipboard_sync = ClipboardSync::Synced`, and calls `self.place_pasted_patch(patch, None)`.
  - `finish_web_clipboard_paste_empty(&mut self)`: if `self.clipboard` is `Some(local)`, calls `self.place_pasted_patch(local, None)`; otherwise sets `self.status_message = "Clipboard has no image"`.
  - `finish_web_clipboard_paste_error(&mut self, msg: &str)`: falls back to `self.clipboard` if present (non-failing status); otherwise sets a non-failing `"Clipboard unavailable"` status (`tracing::warn!` records `msg`).
  - `finish_web_clipboard_copy_ok(&mut self)`: sets `self.clipboard_sync = ClipboardSync::Synced`.
  - `finish_web_clipboard_copy_error(&mut self, msg: &str)`: keeps `self.clipboard` intact, sets `self.clipboard_sync = ClipboardSync::LocalOnly`, logs warning, and updates `self.status_message` to a clear non-failing `(in-app only)` message (e.g., `"Clipboard write denied (in-app only)"` when permission is denied).

## Browser Bridge (`crates/crust-app/src/web_clipboard.rs`, `wasm32` only)

Mirrors `web_io.rs`: `#[wasm_bindgen(inline_js = ...)]`, `mpsc::channel()`, `wasm_bindgen_futures::spawn_local`, and `ctx.request_repaint()`.

- `WebClipboardEvent`: `PasteBytes(Vec<u8>)`, `PasteEmpty`, `PasteError(String)`, `CopyOk`, `CopyError(String)`.
- `WebClipboardBridge`:
  - Installs a single `window` `paste` listener with `imagePasteEnabled` synchronized each frame to `self.state.modal == ActiveModal::None && !ctx.egui_wants_keyboard_input()`.
  - **`paste` event (`ClipboardEvent.clipboardData.items`):**
    - If `!imagePasteEnabled`, return immediately so modal inputs and `Place Text` receive normal text paste.
    - Scan items for `kind === "file"` and `type.startsWith("image/")` (preferring `image/png`).
    - If no image item is present, do not intercept (allow default behavior without clobbering status).
    - If an image item is found, call `event.preventDefault()`, `event.stopPropagation()`, record `lastImagePasteMs = performance.now()`, and convert to PNG bytes client-side:
      - `image/png`: reject if `blob.size > 32 MiB`, otherwise read `arrayBuffer()`.
      - Other `image/*`: decode with `createImageBitmap(blob)`, check `1 <= width, height <= 16384` and `width * height * 4 <= 64 MiB`, draw onto a detached `<canvas>`, export via `toBlob(..., "image/png")`, always call `bitmap.close()`, and reject if encoded PNG exceeds `32 MiB`.
    - Emit `PasteBytes` (or `PasteError` on oversized/corrupt decode).
  - **`ReadImage` (`navigator.clipboard.read()`):**
    - Called for explicit `Edit -> Paste` / `Ctrl+V` when permitted.
    - If a `paste` event already delivered an image within the current shortcut window (`lastImagePasteMs`), avoid duplicating placement.
    - If `navigator.clipboard?.read` is unavailable, emit `PasteEmpty` so `PaintAppState` falls back to the in-app clipboard cleanly.
    - Inspect returned `ClipboardItem`s for `image/png` (preferred) or another `image/*` MIME type; apply the exact same client-side PNG/transcode size and dimension bounds.
    - Emit `PasteBytes` on image, `PasteEmpty` if no image item exists, or `PasteError` on `NotAllowedError` / decode failure.
  - **`WritePng(bytes)` (`navigator.clipboard.write()`):**
    - If `navigator.clipboard?.write` or `ClipboardItem` is unavailable, emit `CopyError("Clipboard image write API is unavailable")`.
    - Otherwise write `new ClipboardItem({ "image/png": new Blob([new Uint8Array(bytes)], { type: "image/png" }) })`.
    - Emit `CopyOk` on success or `CopyError` on rejection (never leaving unhandled promise rejections).
- **`PaintApp` integration (`crates/crust-app/src/app.rs`):**
  - Hold `#[cfg(target_arch = "wasm32")] web_clipboard: WebClipboardBridge`.
  - In `pump_web_clipboard(&mut self, ctx: &egui::Context)`: sync `imagePasteEnabled`, drain `WebClipboardEvent`s (re-checking `modal == ActiveModal::None && !ctx.egui_wants_keyboard_input()` before applying `PasteBytes` / `PasteEmpty` / `PasteError`), and dispatch queued `WebClipboardIntent`s.
  - Call `pump_web_clipboard` alongside `pump_web_io` in `render_ui`.
  - Do NOT add `event.preventDefault()` for `Ctrl+C` / `Ctrl+X` / `Ctrl+V` in `web/boot.js`, because suppressing `keydown` suppresses the browser's native `copy` / `cut` / `paste` events.

## Privacy, Security, and CSP

- Zero outbound network requests (`fetch`, `XMLHttpRequest`, `WebSocket` are never called).
- Zero inline `<script>` tags in `web/index.html`; JS lives inside `#[wasm_bindgen(inline_js = ...)]` compiled into `crust_app.js`, preserving `script-src 'self' 'wasm-unsafe-eval'`, `connect-src 'self'`, and `img-src 'self' blob: data:`.
- Bounded allocations (`32 MiB` encoded PNG, `64 MiB` RGBA8, `1..=16384` px) protect browser memory against malformed or oversized clipboard payloads.

## Cross-Spec Impact

- `paint-ui`: adds `WebAssembly Browser Clipboard Image Copy and Paste` and removes the stale `NoopClipboard` exception from `## Surface Parity`; preserves `System Clipboard Image Copy and Paste` and all existing scenarios verbatim.
- `png-io`: reuses existing `Canvas::from_png_bytes_budgeted` and `Canvas::to_png_bytes` contracts without altering them.
- All other specs remain unaffected.

## Surface Parity

- Desktop GUI (`crust-app`): `ArboardClipboard` / bounded `wl-paste` synchronous path sharing `decode_bounded_clipboard_png` and `place_pasted_patch`.
- WebAssembly (`wasm32`): async `WebClipboardBridge` (`paste` events, `navigator.clipboard.read()`, `navigator.clipboard.write()`) sharing the same PNG bounds, undo/cancel semantics, and in-app fallback.
- CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`): `gui-only:` interactive OS/browser clipboard sync has no headless CLI, OpenAPI, or MCP counterpart.
