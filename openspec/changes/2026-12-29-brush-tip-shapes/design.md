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

Let `d = i64::from(style.effective_stamp_size())`. For `d == 1` (including all `Pixel1px` stamps), emit only `center`. Otherwise:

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

`for_each_brush_stamp_pixel(center: Point, style: StrokeStyle, visit: impl FnMut(Point))` yields raw (unclipped) pixel coordinates using wrapping `i32` offset math for `center` (or clipped `i64` bounds inside `Canvas::draw_brush_stamp_styled` to remain O(stamp area) on the canvas even near `i32::MIN`/`i32::MAX`).

### O(1) Exact `stroke_reaches_canvas` Parity

`stamp_touches_canvas(width, height, center, style)` runs in `O(1)` and matches `draw_brush_stamp_styled` pixel-for-pixel for all 5 tips:

1. Compute clipped offset box `[col_start..=col_end] x [row_start..=row_end]`. If empty, return `false`.
2. If `d == 1`: return `true` (box already proved `center` is in bounds).
3. `Square`: return `true` (any in-bounds offset cell is painted).
4. Let `(dx, dy) = (0.clamp(col_start, col_end), 0.clamp(row_start, row_end))` be the box point closest to the stamp center (minimizing both `|ux|` and `|uy|` simultaneously since the stamp center is at `(parity/2, parity/2)` — Wait: for even `d`, `parity == 1`, so `ux = 2*dx - 1` is minimized when `dx` is `0` or `1`; we clamp `0` and check closest point properly using `target = if parity == 1 { ... }` or check exact minimum `|ux|`: specifically `dx_best = 0` or `1` when both in range; clamping `0` gives `ux = -1`, `dx = 1` gives `ux = +1`, both have `|ux| = 1`, and for `col_start >= 1` clamping `0` gives `col_start`, for `col_end <= 0` clamping `0` gives `col_end`).
5. `Round`: `ux*ux + uy*uy <= d*d`.
6. `Diamond`: `ux.abs() + uy.abs() <= d`.
7. `Dither`: check whether `(dx, dy)` lies inside the `Round` disc; if not, return `false`. If its world coordinate `(wx, wy) = (cx + dx, cy + dy)` has even parity (`((wx ^ wy) & 1) == 0`), return `true`. Otherwise, check its at-most-4 axis neighbors `(dx±1, dy)` and `(dx, dy±1)` that remain inside the clipped box — any neighbor flips parity to even, so if any such neighbor lies inside the `Round` disc, return `true`, else `false`. (Proof: any non-empty subset of a box on the `Round` disc containing `(dx, dy)` that is not solely `{(dx, dy)}` must contain at least one axis neighbor of `(dx, dy)` in the box, because the disc is convex and the box is axis-aligned.)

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
  - Live mode sends `"tip": spec.tip.as_str()` in `POST /v1/draw/stroke`.
  - Headless mode uses `StrokeStyle::new(spec.size, false).with_tip(spec.tip)` and emits `"brush_tip": "round"` in `canvas_state_json`.
- `crust-mcp`:
  - `draw_stroke` schema adds optional `"tip"` enum (`["round", "square", "pixel_1px", "diamond", "dither"]`).
  - `build_draw_argv` forwards `--tip <val>` when present.

### GUI (`02 // BRUSH` in Milestone 2)

- Both `ContextualSidebar` and `SlimRailTopStrip` expose 5 compact tip selector cards labelled `RND`, `SQR`, `1PX`, `DMD`, `DTH` with accessible labels and WCAG AAA contrast tokens.
- The live 1:1 stamp preview consumes `crust_core::for_each_brush_stamp_pixel` directly so preview and committed stroke never diverge.
