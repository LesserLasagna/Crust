# Design: Brush Tip Shapes (#212)

## Architecture

All brush tip geometry lives in `crust-core` (`crates/crust-core/src/tools.rs`) as a single source of truth shared by headless rasterization, O(1) history reachability checks, CLI/API/MCP, and GUI/WASM 1:1 stamp previews. No `unsafe` code and no new dependencies are introduced.

### Wire Format and Core Types

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BrushTip {
    #[default]
    Round,
    Square,
    Pixel1px,
    Diamond,
    Dither,
}
```

- `BrushTip::ALL: [Self; 5] = [Round, Square, Pixel1px, Diamond, Dither]`
- Wire strings via `as_str` / `from_wire`:
  - `Round` <-> `"round"`
  - `Square` <-> `"square"`
  - `Pixel1px` <-> `"pixel_1px"`
  - `Diamond` <-> `"diamond"`
  - `Dither` <-> `"dither"`
- `StrokeStyle` gains `pub tip: BrushTip` (default `BrushTip::Round`).
  - `StrokeStyle::new(size, filled)` sets `tip: BrushTip::Round` for backwards compatibility.
  - `StrokeStyle::with_tip(mut self, tip: BrushTip) -> Self`.
  - `StrokeStyle::effective_stamp_size(self) -> u16` returns `1` for `BrushTip::Pixel1px`, else `self.effective_size()`.
  - `Pixel1px` preserves the stored `StrokeStyle::size` so switching away from `1PX` restores the user's prior brush diameter.

### Exact Stamp Geometry

Let `d = i64::from(style.effective_stamp_size())`. For `d == 1` (including all `Pixel1px` stamps), emit `center` subject to `Dither` world-parity filtering (`(((wx ^ wy) & 1) == 0)` for `BrushTip::Dither`; odd-parity size-1 `Dither` stamps emit 0 pixels). Otherwise:

- `min_off = -((d - 1) / 2)`
- `max_off = d / 2`
- `parity = (d - 1) % 2`
- `ux = 2 * dx - parity`, `uy = 2 * dy - parity` for `(dx, dy)` in `[min_off..=max_off]^2`.

Per-tip membership predicates using `i64` arithmetic (overflow-safe for extreme `i32` coordinates):

- `Pixel1px`: `dx == 0 && dy == 0` (`d = 1`, ignoring `style.size`).
- `Round`: `ux * ux + uy * uy <= d * d` (identical to existing circular brush behavior).
- `Square`: all `(dx, dy)` in `[min_off..=max_off]^2`.
- `Diamond`: `ux.abs() + uy.abs() <= d`.
- `Dither`: `ux * ux + uy * uy <= d * d && (((center.x.wrapping_add(dx)) ^ (center.y.wrapping_add(dy))) & 1) == 0`.

World-aligned `Dither` parity (`((x ^ y) & 1) == 0` using the absolute world pixel coordinates `(center.x + dx, center.y + dy)`) guarantees the checkerboard stays anchored across consecutive overlapping Bresenham steps instead of filling solid or strobing.

`for_each_brush_stamp_pixel(center: Point, style: StrokeStyle, visit: impl FnMut(Point))` and `Canvas::draw_brush_stamp_styled` share the same internal `for_each_stamp_in_bounds` traversal, yielding raw (unclipped) wrapping `i32` coordinates for previews and clipped `i64` bounds inside `Canvas::draw_brush_stamp_styled` so extreme `i32::MIN`/`i32::MAX` coordinates stay O(stamp area on canvas).

### Exact Stamp Reachability (`stamp_touches_canvas`) and Clipped-Segment `stroke_reaches_canvas`

`stamp_touches_canvas(width, height, center, style)` runs in `O(1)` per stamp and matches `draw_brush_stamp_styled` pixel-for-pixel for all 5 tips, sharing `clipped_stamp_box` and `stamp_contains_offset` with rasterization:

1. Compute `clipped_stamp_box(width, height, center, style)`. If `None`, return `false`.
2. Let `(dx, dy) = (0.clamp(col_start, col_end), 0.clamp(row_start, row_end))` be the box point closest to the stamp center, minimizing both `|ux|` and `|uy|` simultaneously. For even `d` (`parity == 1`), `dx = 0` (`ux = -1`) and `dx = 1` (`ux = +1`) both achieve `|ux| = 1`; clamping `0` yields `col_start` when `col_start >= 1`, `col_end` when `col_end <= 0`, and `0` when both `0` and `1` are in range.
3. Evaluate `stamp_contains_offset(style.tip, d, parity, cx + dx, cy + dy, dx, dy)`. If `true`, return `true`. (Handles `Square`, `Pixel1px`, `Round`, `Diamond`, even-parity `Dither`, and `d == 1` identically to rasterization.)
4. If `style.tip != BrushTip::Dither || d == 1`, return `false`.
5. For `Dither` with `d >= 2`, check the at-most-4 axis neighbors `(dx±1, dy)` and `(dx, dy±1)` inside the clipped box via `stamp_contains_offset(style.tip, ...)`. Because `(dx, dy)` minimizes `ux^2` and `uy^2`, if it was outside the disc every in-box neighbor also fails; if it was inside with odd parity, any in-box axis neighbor inside the disc has even parity and returns `true`.

`Canvas::stroke_reaches_canvas` walks the bounded clipped-segment Bresenham steps from `for_each_line_point` (which preserves the unclipped segment's exact phase via `O(1)` `i128` major-axis step clipping, avoiding endpoint-distortion bugs such as size-1 odd-parity `Dither` diagonals) and checks `stamp_touches_canvas` at each visited step.

All five brush tips intentionally share this single phase-preserving line walker. A segment such as `(-13, 0) -> (10, -2)` on a `16x16` canvas genuinely misses `y >= 0` on the true unclipped Bresenham line (the old `y = 0` pixel was solely a Liang-Barsky restart artifact), and splitting `Round` vs `Dither` onto divergent line walkers would cause tips to disagree on identical endpoints.

### Shape Tools

`draw_rect` and `draw_ellipse` outlines remain circular (`StrokeStyle::new(self.style.size, self.style.filled)` in `PaintAppState::end_stroke` / preview, and `StrokeStyle::new(thickness, ...)` in API/CLI). `Canvas::draw_line` uses `style.effective_stamp_size()` and `draw_brush_stamp_styled` so freehand `Pencil`/`Eraser` strokes render the selected tip cleanly; `api/handlers.rs` and `headless.rs` also use `draw_brush_stamp_styled` for stroke points.

### API, CLI, and MCP

- `openapi/crust-api.yaml`:
  - `components.schemas.BrushTip`: `type: string`, `enum: [round, square, pixel_1px, diamond, dither]`, `default: round`.
  - `DrawStrokeRequest.properties.tip`: `$ref: '#/components/schemas/BrushTip'`.
  - `StateResponse.properties.brush_tip`: `$ref: '#/components/schemas/BrushTip'` (in `required`).
- `crust-app/src/api/schema.rs` & `handlers.rs`:
  - `ApiCommand::DrawStroke` carries `tip: BrushTip` (default `Round` when omitted, rejected with 422/400 on unknown string).
  - `exec_draw_stroke` calls `state.set_brush_tip(tip)`, builds `StrokeStyle::new(size, false).with_tip(tip)`, and draws with `draw_brush_stamp_styled`.
  - `state_to_json` emits `"brush_tip": state.brush_tip().as_str()`.
- `crust-cli`:
  - `StrokeSpec.tip: BrushTip`, `--tip <round|square|pixel_1px|diamond|dither>` parsed via `BrushTip::from_wire` (exit `2` on unknown value).
  - Live mode omits `"tip"` when `spec.tip == BrushTip::Round` (preserving compatibility with older desktop sessions) and sends `"tip": spec.tip.as_str()` for non-`Round` tips in `POST /v1/draw/stroke`.
  - Headless mode uses `StrokeStyle::new(spec.size, false).with_tip(spec.tip)` and emits `"brush_tip": BrushTip::default().as_str()` in `canvas_state_json`.
- `crust-mcp`:
  - `draw_stroke` schema derives its optional `"tip"` enum directly from `BrushTip::ALL` / `BrushTip::as_str`.
  - `build_draw_argv` forwards `--tip <val>` when present.

### GUI (`02 // BRUSH` in Milestone 2)

- Both `ContextualSidebar` and `SlimRailTopStrip` expose 5 compact tip selector cards labelled `RND`, `SQR`, `1PX`, `DMD`, `DTH` with accessible labels and WCAG AAA contrast tokens.
- The live 1:1 stamp preview consumes `crust_core::for_each_brush_stamp_pixel` directly so preview and committed stroke never diverge.
