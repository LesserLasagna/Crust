# Proposal: Bound Flood-Fill Seed Stack and Validate GPU Texture Bounds

## Why

GitHub issue `#171` reports two robustness hazards:
1. Pathological `flood_fill` inputs (such as alternating full rows and 1-pixel comb teeth) can grow the scanline seed `Vec<(i32, i32)>` without bound, risking excessive memory consumption.
2. `PaintApp::sync_texture` uploads the canvas via `ctx.load_texture` / `handle.set` without validating canvas dimensions against the renderer's `max_texture_side` limit (capped at `MAX_PNG_DIMENSION`) or verifying the RGBA byte length before calling `egui::ColorImage::from_rgba_unmultiplied`.

## What Changes

- Bound `Canvas::flood_fill`'s scanline seed stack in `crates/crust-core/src/tools.rs` via a private `SeedQueue` that caps the live stack at `MAX_FLOOD_FILL_STACK` and spills excess seeds into a lazily allocated 1-bit-per-pixel deduplicated `SeedBitset`, refilling in bounded batches without losing connected pixels or leaking across pre-existing replacement pixels.
- Guard `PaintApp::sync_texture` in `crates/crust-app/src/app.rs` with `texture_upload_error` checking non-zero dimensions, `max_texture_side.min(MAX_PNG_DIMENSION)`, and exact RGBA byte length before allocating/uploading to `egui::TextureHandle` or `ctx.load_texture`. On failure, clear any stale texture handle, log a warning once per distinct error, update `status_message`, and render a non-panicking notice in the viewport.
- Add unit tests for pathological flood-fill patterns (checkerboard, comb exceeding `MAX_FLOOD_FILL_STACK`, pre-existing replacement barrier, spiral/maze) and oversized texture upload guards (initial oversized load, resize overflow clearing stale handle, recovery when resized back within bounds).

Out of scope: changing `crates/crust-core/src/io.rs` PNG file loading budgets, modifying `crust-cli` / `openapi/crust-api.yaml` / `crust-mcp` public schemas, or adding new dependencies.

## Cross-Spec Impact

- `canvas-core`: tightens `Requirement: Iterative Flood Fill and Color Picking` to document bounded scanline seed stack growth and deduplicated overflow spilling with exact connected-component semantics.
- `paint-ui`: adds `Requirement: Renderer Texture Bounds Guard` specifying non-panicking validation against `max_texture_side`, `MAX_PNG_DIMENSION`, and exact RGBA buffer length prior to GPU texture upload.
- All other specs: unchanged.

## Surface Parity

- Desktop GUI (`crust-app`): uses the bounded `crust-core` `flood_fill` and enforces the renderer `max_texture_side` / `MAX_PNG_DIMENSION` texture upload guard in `PaintApp::sync_texture` with non-panicking viewport/status error reporting.
- WebAssembly (`wasm32`): runs the identical `crust-core` `flood_fill` and `PaintApp::sync_texture` guard against WebGL's reported `max_texture_side`.
- CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`): inherit the bounded `crust-core` `flood_fill` automatically without API changes; GPU texture upload guarding is `gui-only:` because headless CLI/API/MCP surfaces never upload GPU textures.
