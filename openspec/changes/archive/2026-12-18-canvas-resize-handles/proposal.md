# Proposal: Interactive Canvas Resize Handles and Crop/Stretch Options

## Why

GitHub issue `#113` asks to make resizing the canvas fast and intuitive like classic Paint across both Desktop and WebAssembly. Currently users can only resize via a text modal (`Edit -> Resize...`) that hardcodes `Crop / Extend` mode and lacks an aspect-ratio lock, even though `crust-api`, `crust-cli`, and `crust-mcp` already support both `crop` and nearest-neighbor `stretch` modes.

## What Changes

- Add shared `ResizeMode` (`Crop`, `Stretch`) and `Canvas::resize_stretch` (nearest-neighbor resampling) in `crates/crust-core` so `crust-app`, `crust-api`, and `crust-cli` share one pure-Rust implementation matching `POST /v1/canvas/resize` (`mode: crop | stretch`).
- Add interactive drag handles (`Right`, `Bottom`, `BottomRight`) outside the canvas border in `crates/crust-app` (`state/resize.rs`, `app/resize_handles.rs`) with forgiving hitboxes, directional resize cursors, a non-mutating dashed preview outline, and live `WxH → PWxPH` dimensions in the status bar.
- Committing a handle drag (pointer release) applies a `Crop / Extend` resize (filling exposed area with `secondary_color`) and pushes a single undo/redo snapshot; releasing at unchanged dimensions or pressing `Escape` is a clean no-op.
- Expose `Image -> Resize Canvas...` (retaining `Edit -> Resize...`) and enhance `ActiveModal::ResizeCanvas` with a `Crop / Extend` vs `Stretch (nearest-neighbor)` mode selector, an optional `Lock aspect ratio` toggle, and `[1, 16384]` dimension validation.

Affected crates: `crust-core`, `crust-app`, `crust-cli` (deduplicating nearest-neighbor helper). No new Cargo dependencies and no `deny.toml` license impact. `openapi/crust-api.yaml` and `crust-mcp` require no schema changes.

## Out of Scope

- Top, left, top-left, top-right, or bottom-left anchor handles (content-shifting resize).
- Smooth/bilinear/bicubic resampling algorithms beyond nearest-neighbor stretch.
- Live pixel resampling preview during handle drags (handles use classic Paint `Crop / Extend` outline preview).
- Changing `POST /v1/canvas/resize`, `crust-cli canvas resize`, or `crust-mcp` `canvas_resize` contracts.

## Cross-Spec Impact

- `canvas-core`: modifies `Pixel Access, Dirty Tracking, Clear, and Resize` to document `ResizeMode` (`Crop`, `Stretch`) and `Canvas::resize_stretch` using exact integer floor nearest-neighbor mapping with same-dimension no-op and overflow safety; existing `Canvas::resize` behavior is unchanged.
- `paint-ui`: modifies `Built-In Modals and PNG File Lifecycle` to expose `Image -> Resize Canvas...` with mode selector, aspect-ratio lock, and `[1, MAX_PNG_DIMENSION]` bounds, and adds `Interactive Canvas Resize Handles and Preview`. Existing `Classic Paint Layout and Crisp Pixel Viewport` zoom `[0.25, 16.0]`, `Keyboard Shortcuts with Modal Input Suppression` (`Escape` cancels active resize drag), `Factory UI Nocturne Forge Theme Tokens`, and `Pixel Grid Is Display-Only` remain preserved.
- `crust-api`, `crust-cli`, `crust-mcp`: contracts are unchanged; `crust-app/src/api/handlers.rs` and `crust-cli/src/headless.rs` delegate nearest-neighbor stretching to `crust_core::Canvas::resize_stretch`.
- `png-io`: `MAX_PNG_DIMENSION` (`16_384`) aligns resize bounds with PNG import/export limits.
- `telemetry`, `error-insight`, `release-observability`, `alerting`, `product-analytics`, `factory-pipeline`, `code-review`, `quality-gate`: unaffected; no new telemetry events, feature flags, or CI changes.

## Surface Parity

- Desktop GUI (`crust-app`): interactive right, bottom, and bottom-right canvas resize handles with outline preview, directional cursors, live status-bar dimensions, and enhanced `Image -> Resize Canvas...` modal (`Crop / Extend` vs `Stretch (nearest-neighbor)`, `Lock aspect ratio`, single undo entry per commit, no-op ignored).
- WebAssembly (`wasm32`): runs identical `PaintAppState` resize state and `resize_handles.rs` rendering through `eframe::WebRunner` with matching clamping (`1..=16_384`), preview outline, cursors, modal controls, and undo behavior without OS-specific APIs or network calls.
- CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`): already expose `POST /v1/canvas/resize` (`mode: crop | stretch`, optional `fill`), `crust-cli canvas resize`, and `crust-mcp` `canvas_resize`. Sharing `crust_core::Canvas::resize_stretch` guarantees identical nearest-neighbor pixels across all three surfaces.
- `gui-only:` interactive drag handles, dashed outline preview, directional resize cursors, and the modal `Lock aspect ratio` toggle exist solely for pointer/dialog interaction and have no CLI/OpenAPI/MCP equivalent.
