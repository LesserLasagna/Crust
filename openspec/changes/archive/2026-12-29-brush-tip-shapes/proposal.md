# Proposal: Brush Tip Shapes (Round, Square, Pixel 1px, Diamond, Dither) (#212)

## Why

Crust's freehand `Pencil` and `Eraser` tools currently rasterize only circular stamps (`Round`), limiting pixel-art workflows that rely on crisp square brushes, hard 1 px pixel mode, diamond markers, and world-aligned checkerboard dithering. Adding brush tip shapes across core, API, CLI, MCP, and GUI gives users consistent pixel-art brush geometry on every surface without drift.

## What Changes

- **`crust-core`**:
  - Add `BrushTip` enum (`Round` default, `Square`, `Pixel1px`, `Diamond`, `Dither`) with `ALL`, `as_str`, and `from_wire` (`"round"`, `"square"`, `"pixel_1px"`, `"diamond"`, `"dither"`). Re-export from `crust_core`.
  - Add `pub tip: BrushTip` to `StrokeStyle` (default `BrushTip::Round`), `with_tip`, and `effective_stamp_size` (`1` for `Pixel1px`, preserving stored `size`).
  - Add single-authority `for_each_brush_stamp_pixel` (and `brush_stamp_bounds`) helper in `crust-core` used by both `Canvas::draw_brush_stamp_styled` and the GUI 1:1 stamp preview.
  - Keep `Canvas::draw_brush_stamp` delegating to `Round`, update `Canvas::draw_line` to use `effective_stamp_size()` and `draw_brush_stamp_styled`, keep `draw_rect`/`draw_ellipse` outlines circular, keep per-stamp `stamp_touches_canvas` O(1) and exact pixel-for-pixel for all 5 tips, and preserve exact Bresenham phase in `stroke_reaches_canvas` via bounded clipped-segment traversal (including size-1 odd-parity `Dither` diagonals).
- **`openapi/crust-api.yaml` & `crust-app` API/state**:
  - Add `BrushTip` schema component (`round`, `square`, `pixel_1px`, `diamond`, `dither`, default `round`).
  - Add optional `tip` to `DrawStrokeRequest` (`POST /v1/draw/stroke`) and required `brush_tip` to `StateResponse` (`GET /v1/state`).
  - Update `PaintAppState` with `brush_tip()` / `set_brush_tip()`, use `draw_brush_stamp_styled` in `begin_stroke`, and keep `commit_shape` using `StrokeStyle::new(self.style.size, self.style.filled)` (circular outlines).
- **`crust-cli` & `crust-mcp`**:
  - Add `tip: BrushTip` and `--tip <round|square|pixel_1px|diamond|dither>` to `crust-cli draw stroke` (live and `--file` headless), emit `brush_tip` in headless state JSON, and exit `2` on invalid values.
  - Add optional `tip` enum property to `crust-mcp`'s `draw_stroke` tool forwarding `--tip` via argv to `crust-cli --json`.
- **Desktop GUI & WebAssembly (`crust-app`)**:
  - Add 5 compact brush tip selector cards (`RND`, `SQR`, `1PX`, `DMD`, `DTH`) in `02 // BRUSH` across both `ContextualSidebar` and `SlimRailTopStrip`, using `crust_core::for_each_brush_stamp_pixel` for the live 1:1 stamp preview, preserving WCAG AAA accessibility contrast, and compiling cleanly for `wasm32`.
- **Dependencies**: zero new crate dependencies; no `deny.toml` license impact; no `unsafe` code.

## Cross-Spec Impact

- `canvas-core`: extends `StrokeStyle` and brush stamp/line rasterization with `BrushTip`; `draw_rect` and `draw_ellipse` outlines remain circular.
- `crust-api`: adds optional `tip` to `POST /v1/draw/stroke` and required `brush_tip` to `GET /v1/state` matching `openapi/crust-api.yaml`.
- `crust-cli`: adds `--tip` to `draw stroke` across live and headless modes and emits `brush_tip` in headless state JSON.
- `crust-mcp`: adds optional `tip` enum to `draw_stroke`, strictly delegating `--tip` via argv to `crust-cli --json`.
- `paint-ui`: adds tip selector cards in `02 // BRUSH` for both sidebar and slim-rail layouts and switches the 1:1 stamp preview to the shared `crust-core` geometry helper.
- `png-io`, `telemetry`, `release-observability`, `quality-gate`, `factory-pipeline`, `error-insight`, `alerting`, `product-analytics`, `code-review`: unaffected; PNG encoding, telemetry payloads, and release gates are unchanged.

## Surface Parity

- **Desktop GUI (`crust-app`)**: `02 // BRUSH` shows the 5 tip selector cards (`RND`, `SQR`, `1PX`, `DMD`, `DTH`) in both `ContextualSidebar` and `SlimRailTopStrip`, renders the active tip in the 1:1 stamp preview, and paints strokes with `PaintAppState`'s active `BrushTip`.
- **WebAssembly (`wasm32`)**: compiles and runs the exact same `crust-core` stamp geometry, `PaintAppState`, and `tool_options` UI 100% client-side in the browser.
- **CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)**: `POST /v1/draw/stroke` accepts optional `tip`, `GET /v1/state` returns required `brush_tip`, `crust-cli draw stroke` accepts `--tip` (live and `--file` headless), and `crust-mcp` `draw_stroke` exposes optional `tip` forwarded as `--tip` to `crust-cli --json`.

## Out of Scope

- Custom image/bitmap brush tip import, scatter/jitter/pressure dynamics, or per-tip shape outlines for `Rect`/`Ellipse` (shape outlines intentionally stay circular).
