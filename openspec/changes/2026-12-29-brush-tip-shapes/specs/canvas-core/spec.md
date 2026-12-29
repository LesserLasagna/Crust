## MODIFIED Requirements

### Requirement: Smooth Brush, Eraser, and Line Rasterization
`Canvas` SHALL rasterize brush stamps of effective diameter `style.effective_stamp_size()` using the active `BrushTip` (`Round`, `Square`, `Pixel1px`, `Diamond`, `Dither`) along integer Bresenham segments with bounds clipping so fast pointer drags leave no gaps and extreme coordinates remain bounded.

#### Scenario: Continuous stroke along line segment
- GIVEN a canvas and a `StrokeStyle` with `size >= 1`
- WHEN `draw_line` renders between two points
- THEN every integer step on the segment receives the active brush stamp without gaps in any direction

#### Scenario: Extreme off-canvas coordinates terminate cleanly
- GIVEN coordinates at `i32::MIN` and `i32::MAX`
- WHEN `draw_line` or `draw_brush_stamp` executes
- THEN bounds clipping prevents overflow and finishes in bounded time

#### Scenario: Stroke reach matches exact circular brush stamp geometry
- GIVEN a canvas and a large round brush whose bounding box clips a corner without painting any pixel (such as diameter `20` at `(-8, -8)` on `16x16`)
- WHEN `Canvas::stroke_reaches_canvas` is called compared with `draw_brush_stamp` and `draw_line`
- THEN it returns `false` when no circular stamp pixel lands on the canvas and `true` when at least one pixel would be painted (such as `(-7, -7)`)

## ADDED Requirements

### Requirement: Brush Tip Shapes and Stamp Geometry
`crust-core` SHALL export `BrushTip` (`Round`, `Square`, `Pixel1px`, `Diamond`, `Dither`, default `Round`) with wire helpers, extend `StrokeStyle` with `tip`, `with_tip`, and `effective_stamp_size`, and share `for_each_brush_stamp_pixel` with `draw_brush_stamp_styled`. `Dither` SHALL enforce `(((x ^ y) & 1) == 0)`. Per-stamp `stamp_touches_canvas` SHALL be exact in `O(1)`, and `stroke_reaches_canvas` SHALL use phase-preserving clipped-segment traversal.

#### Scenario: Each brush tip rasterizes its exact geometry and preserves size
- GIVEN a canvas and `StrokeStyle` with `size = 5` and each `BrushTip` (`Round`, `Square`, `Pixel1px`, `Diamond`, `Dither`)
- WHEN `draw_brush_stamp_styled` runs at `center`
- THEN `Pixel1px` paints only `center` while keeping `style.size == 5`, `Square` fills the `5x5` box, `Round` uses `ux*ux + uy*uy <= d*d`, `Diamond` uses `|ux| + |uy| <= d`, and `Dither` filters `Round` to pixels with `((x ^ y) & 1) == 0`

#### Scenario: World-aligned dither remains checkerboard-stable across stroke steps
- GIVEN a canvas and a `StrokeStyle` with `tip: BrushTip::Dither` at any size (`size >= 1`)
- WHEN `draw_line` or `draw_brush_stamp_styled` renders across single or overlapping consecutive points
- THEN every painted pixel satisfies `((x ^ y) & 1) == 0`, odd-parity pixels remain unpainted (including size-1 lines such as `(0, 0) -> (3, 0)` painting only `(0, 0)` and `(2, 0)`), and an isolated odd-parity size-1 `Dither` stamp paints 0 pixels with `stroke_reaches_canvas == false`

#### Scenario: Stroke reach matches dirty state exactly for all five tips
- GIVEN a canvas and odd/even brush diameters near canvas edges and corners for every `BrushTip`
- WHEN `Canvas::stroke_reaches_canvas` is compared against `draw_brush_stamp_styled` and `draw_line`
- THEN `stroke_reaches_canvas` equals `canvas.is_dirty()` in every case including 1 px and corner-clipped `Dither` stamps
