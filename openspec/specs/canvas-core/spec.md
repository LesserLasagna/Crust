# Specification: Canvas Core

## Purpose

Defines Crust's headless RGBA8 pixel canvas, color palette, raster drawing tools, non-mutating shape preview helpers, and bounded undo/redo history in `crust-core`.

## Cross-Spec Impact

- `paint-ui` consumes `crust_core::version::format_window_title` for native desktop window titles and browser `document.title` updates.
- `paint-ui` consumes the `History` timeline metadata, `jump_to`, `Canvas::thumbnail`, and `Canvas::diff_bounds` for its miniature history timeline and undo/redo highlight.
- `release-observability`, `crust-cli`, `crust-api`, and `crust-mcp` continue consuming `crust_core::version::release_version()` unchanged so all shipped surfaces agree on one canonical version string.

## Surface Parity

- Desktop GUI: `crust-app` renders and mutates `Canvas` directly on native desktop, including `ResizeMode` (`Crop`, `Stretch`), `Canvas::resize_stretch`, and versioned native window titles (`crust_core::version::format_window_title`).
- WebAssembly: `crust-app` compiled for `wasm32-unknown-unknown` runs the exact same `crust-core` `Canvas`, `ResizeMode`, `History`, raster logic, and versioned browser `document.title` formatting 100% client-side.
- CLI/OpenAPI/MCP: `crust-cli`, `openapi/crust-api.yaml`, and `crust-mcp` expose the same `Canvas` operations, `crop`/`stretch` resize semantics (`crust-cli canvas resize`, `POST /v1/canvas/resize`, `crust-mcp canvas_resize`), and canonical `crust_core::version::release_version()` reporting unchanged.

## Requirements

### Requirement: Alpha-Composited Image Placement and Preview
`Canvas` SHALL provide `composite_region` and `copy_rgba_with_composite_preview` to composite a `SelectionBuffer` at a target `Point` using Porter-Duff `source-over` alpha blending with bounds clipping, preserving underlying pixels where source alpha is `0`, blending semi-transparent pixels accurately, marking `dirty` on `composite_region` when in-bounds pixels are written, and leaving `self` and `self.is_dirty()` untouched during `copy_rgba_with_composite_preview`.

#### Scenario: Composite transparent and semi-transparent patch over canvas
- GIVEN a canvas with opaque painted pixels and a `SelectionBuffer` containing fully transparent (`alpha = 0`), semi-transparent (`0 < alpha < 255`), and opaque (`alpha = 255`) pixels
- WHEN `composite_region(offset, &patch)` runs
- THEN transparent patch pixels leave the underlying canvas pixels unchanged, opaque patch pixels replace them, semi-transparent pixels blend via Porter-Duff `source-over`, and `is_dirty()` becomes `true`

#### Scenario: Composite preview is non-mutating and clips out-of-bounds offsets
- GIVEN a clean canvas and a `SelectionBuffer` at a negative or partially out-of-bounds `Point`
- WHEN `copy_rgba_with_composite_preview(&mut out, offset, &patch)` runs
- THEN `out` contains the clipped Porter-Duff `source-over` preview while `self.as_rgba()` and `self.is_dirty()` remain unchanged

### Requirement: Selection Buffer Nearest-Neighbor Resizing
`SelectionBuffer` SHALL provide `resize_stretch(new_width, new_height)` using nearest-neighbor integer floor mapping (`src = dst * old / new`), validating `1..=MAX_PNG_DIMENSION` and `MAX_CANVAS_RGBA_BYTES` and returning a cloned buffer when dimensions are unchanged.

#### Scenario: Resize selection buffer with nearest-neighbor resampling
- GIVEN a `SelectionBuffer` with distinct RGBA8 pixels
- WHEN `resize_stretch(new_w, new_h)` is called with valid target dimensions vs `0` or over-budget dimensions
- THEN valid calls return a resized `SelectionBuffer` mapping each `(x, y)` to `(x * old_w / new_w, y * old_h / new_h)` (preserving alpha), while invalid dimensions return `CanvasError`

### Requirement: Aligned and Outlined Multi-Line Text Rendering
`crust-core` SHALL provide `TextAlign` (`Left`, `Center`, `Right`), `TextStyle` (`color`, `font_size`, `align`, `outline_width` clamped to `0..=8`, `outline_color`), `Canvas::draw_text_styled`, and `Canvas::copy_rgba_with_text_preview_styled`, rendering glyph outlines before foreground fills, aligning multi-line text to the widest line, and keeping preview non-mutating and pixel-identical to commit.

#### Scenario: Multi-line alignment and outline render cleanly and preview matches commit
- GIVEN a canvas and multi-line text `"HI\nWORLD"` with `TextAlign::Center` (or `Right`), `outline_width: 2`, `outline_color: Color::BLACK`, and `color: Color::WHITE`
- WHEN `copy_rgba_with_text_preview_styled` and `draw_text_styled` run
- THEN the preview buffer equals the committed canvas pixels, `"HI"` is centered (or right-aligned) relative to `"WORLD"`, outline pixels surround glyph blocks in black, foreground pixels remain white, and preview leaves `is_dirty()` `false`

### Requirement: Color Representation and Classic 16-Color Palette
`crust-core` SHALL provide an RGBA8 `Color` type with named standard constants, `[u8; 4]` byte conversions, canonical uppercase hex helpers (`from_hex_rgb`, `from_hex_rgba`, `to_hex_rgb`, `to_hex_rgba`), and a `PALETTE_16` constant containing 16 classic Paint colors.

#### Scenario: Color constructors and byte round-trip
- GIVEN an RGBA color constructed via `Color::rgba(r, g, b, a)` or `Color::rgb(r, g, b)`
- WHEN `to_rgba_bytes()` and `Color::from_rgba_bytes()` are called
- THEN the color channels round-trip identically and `Color::rgb` defaults alpha to `255`

#### Scenario: Hex RGB and RGBA parsing and uppercase formatting
- GIVEN valid `#RRGGBB`, `RRGGBB` (for `from_hex_rgb`), and `#RRGGBBAA` strings alongside malformed inputs
- WHEN `Color::from_hex_rgb`, `Color::from_hex_rgba`, `to_hex_rgb`, and `to_hex_rgba` are called
- THEN valid inputs round-trip to uppercase `#RRGGBB` (or `#RRGGBBAA` when `a < 255`), while wrong lengths, signs, non-ASCII text, or missing `#` on `from_hex_rgba` return `None`

#### Scenario: Classic 16-color palette completeness
- GIVEN the `PALETTE_16` constant
- WHEN inspected by callers or UI palettes
- THEN it contains exactly 16 distinct opaque colors

### Requirement: Canvas Dimension Validation and Buffer Invariants
`Canvas` SHALL store a tightly packed RGBA8 buffer of `width * height * 4` bytes with each side at most `MAX_PNG_DIMENSION` (`16_384`) and total size within `MAX_CANVAS_RGBA_BYTES` (`64 MiB`), rejecting zero dimensions, oversized sides, arithmetic overflows, over-budget sizes, and mismatched buffer lengths without modifying dirty state on construction or resize.

#### Scenario: Reject zero, oversized, overflowing, or over-budget dimensions
- GIVEN a width or height of `0`, a side above `MAX_PNG_DIMENSION` (such as `20000x10` or `16385x1`), or dimensions whose `width * height * 4` overflows `u32`/`usize` or exceeds `MAX_CANVAS_RGBA_BYTES` (such as `4097x4096`)
- WHEN `Canvas::new`, `Canvas::from_rgba`, `Canvas::resize`, or `Canvas::resize_stretch` is called
- THEN it returns `CanvasError::ZeroDimension` or `CanvasError::DimensionsOverflow` without mutating existing state or saved files

#### Scenario: Construct canvas from validated RGBA buffer
- GIVEN valid dimensions `(width, height)` and a byte vector
- WHEN `Canvas::from_rgba` is called with exact length `width * height * 4`
- THEN construction succeeds with `is_dirty() == false`, whereas any other length returns `CanvasError::BufferLengthMismatch`

### Requirement: Pixel Access, Dirty Tracking, Clear, and Resize
`Canvas` SHALL support bounds-safe pixel reads and writes, explicit `dirty` tracking, full-canvas `clear`, top-left-preserving `resize`, and `ResizeMode` (`Crop`, `Stretch`) with nearest-neighbor `resize_stretch` matching integer floor mapping (`src = dst * old / new`).

#### Scenario: Out-of-bounds pixel writes are safe no-ops
- GIVEN an initialized clean canvas
- WHEN `set_pixel` is called with negative coordinates or coordinates `>= width` or `>= height`
- THEN `set_pixel` returns `false` and leaves `is_dirty()` unchanged

#### Scenario: Resize preserves overlapping pixels and fills exposed area
- GIVEN a canvas with painted pixels and a target `(new_width, new_height)`
- WHEN `Canvas::resize` is called with different valid dimensions
- THEN overlapping top-left pixels are preserved, newly exposed pixels equal `fill`, and `is_dirty()` becomes `true`

#### Scenario: Nearest-neighbor stretch resamples canvas cleanly
- GIVEN a canvas with painted pixels and valid target `(new_width, new_height)`
- WHEN `Canvas::resize_stretch` is called with different dimensions
- THEN each destination pixel `(x, y)` copies source `(x * old_w / new_w, y * old_h / new_h)` and `is_dirty()` becomes `true`, while invalid dimensions return `CanvasError` without mutating state

#### Scenario: Same-dimension resize is a no-op
- GIVEN a clean canvas of size `(w, h)`
- WHEN `Canvas::resize(w, h, fill)` or `Canvas::resize_stretch(w, h)` is called
- THEN it returns `Ok(())` and leaves `is_dirty()` unchanged

### Requirement: Smooth Brush, Eraser, and Line Rasterization
`Canvas` SHALL rasterize brush stamps of effective diameter `style.effective_stamp_size()` using the active `BrushTip` (`Round`, `Square`, `Pixel1px`, `Diamond`, `Dither`) along integer Bresenham segments with bounds clipping so fast pointer drags leave no gaps in the stamp-center sequence (before `Dither` parity masking) and extreme coordinates remain bounded.

#### Scenario: Continuous stroke along line segment
- GIVEN a canvas and a `StrokeStyle` with `size >= 1`
- WHEN `draw_line` renders between two points
- THEN every integer step on the segment receives the active brush stamp without gaps in any direction for non-`Dither` tips (while `Dither` masks stamps to even parity `((x ^ y) & 1) == 0`)

#### Scenario: Extreme off-canvas coordinates terminate cleanly
- GIVEN coordinates at `i32::MIN` and `i32::MAX`
- WHEN `draw_line` or `draw_brush_stamp` executes
- THEN bounds clipping prevents overflow and finishes in bounded time

#### Scenario: Stroke reach matches exact circular brush stamp geometry
- GIVEN a canvas and a large round brush whose bounding box clips a corner without painting any pixel (such as diameter `20` at `(-8, -8)` on `16x16`)
- WHEN `Canvas::stroke_reaches_canvas` is called compared with `draw_brush_stamp` and `draw_line`
- THEN it returns `false` when no active brush stamp pixel lands on the canvas and `true` when at least one pixel would be painted (such as `(-7, -7)`)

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
- GIVEN a fresh, clean canvas for each comparison and odd/even brush diameters near canvas edges and corners for every `BrushTip`
- WHEN `Canvas::stroke_reaches_canvas` is compared against `draw_brush_stamp_styled` and `draw_line`
- THEN `stroke_reaches_canvas` equals `canvas.is_dirty()` in every case including 1 px and corner-clipped `Dither` stamps

### Requirement: Rectangle and Ellipse Rasterization
`Canvas` SHALL draw axis-aligned `Rect` and bounding-box `Ellipse` primitives supporting arbitrary drag directions (`start > end`), both outline and filled modes, and degenerate `1x1` or `1xN` bounds.

#### Scenario: Arbitrary drag direction produces symmetric shapes
- GIVEN `start` coordinates greater than `end` coordinates
- WHEN `draw_rect` or `draw_ellipse` is invoked in outline or filled mode
- THEN the resulting raster matches the normalized `(min_x..=max_x, min_y..=max_y)` bounding box

### Requirement: Iterative Flood Fill and Color Picking
`Canvas` SHALL provide an iterative scanline `flood_fill` with a bounded seed stack and deduplicated overflow tracking that avoids unbounded stack growth, preserves exact connected-component filling without leaking across pre-existing replacement pixels, and returns `false` without dirtying when `origin` is out of bounds or already equals the replacement color, alongside `pick_color`.

#### Scenario: Flood fill stops at enclosing boundary
- GIVEN an enclosed region on a canvas
- WHEN `flood_fill(origin, replacement)` runs inside the region
- THEN only the connected component matching the origin color changes to `replacement` and `is_dirty()` becomes `true`

#### Scenario: Pathological pattern stays bounded and exact
- GIVEN a canvas with a dense comb, checkerboard, or spiral pattern exceeding the live seed-stack cap alongside a disconnected target region separated by pre-existing `replacement` pixels
- WHEN `flood_fill(origin, replacement)` runs
- THEN the live seed stack stays bounded, overflow seeds are deduplicated, every connected `target` pixel is filled, pre-existing `replacement` pixels act as traversal barriers, and disconnected `target` regions remain untouched

#### Scenario: Same-color flood fill is a clean no-op
- GIVEN a clean canvas where `origin` already has `replacement` color
- WHEN `flood_fill(origin, replacement)` is called
- THEN it returns `false` and `is_dirty()` stays `false`

#### Scenario: Eyedropper color picking
- GIVEN a canvas with known pixel colors
- WHEN `pick_color(point)` is called inside or outside bounds
- THEN it returns `Some(color)` in bounds and `None` out of bounds

### Requirement: Whole-Operation Stroke, Shape, and Placement
`crust-core` SHALL export `DEFAULT_PRIMARY_COLOR` (`BLACK`), `DEFAULT_SECONDARY_COLOR` (`WHITE`), wire-parseable `StrokeTool`, `ShapeKind`, and `FillMode`, `font_size_for_scale`, `Canvas::stroke_polyline_reaches_canvas`, `Canvas::draw_stroke`, `Canvas::draw_shape` (`ShapeParams::resolve`; interior before outline for `Both`), `Canvas::expand_for_placement`, `Canvas::apply_placement_patch`, and `Canvas::place_canvas`.

#### Scenario: Polyline stroke stamps first point then segments
- GIVEN a canvas, a `StrokeStyle` with any `BrushTip`, and a polyline of points
- WHEN `stroke_polyline_reaches_canvas` and `draw_stroke` are called
- THEN reach checks match on-canvas segments, empty slices are a no-op without mutating, and non-empty slices stamp the first point then draw each consecutive segment

#### Scenario: Shape fill modes resolve defaults and draw interior before outline
- GIVEN `ShapeParams::resolve` with omitted or explicit colors and `FillMode::Outline`, `Filled`, or `Both`
- WHEN `draw_shape` renders a `Line`, `Rect`, or `Ellipse`
- THEN `Filled` defaults to the outline color, `Both` defaults its interior to `secondary` and draws interior before outline, and all shapes use round stroke thickness

#### Scenario: Direct placement validates geometry, expands, and composites alpha
- GIVEN a base canvas and a semi-transparent overlay canvas
- WHEN `place_canvas(overlay, origin, expand_fill)` is called
- THEN placement expands each canvas dimension to the maximum of the base and overlay dimensions using `expand_fill` where needed, alpha-composites with clipping at `origin`, and returns `Err` without mutation when the overlay does not intersect the projected canvas

### Requirement: Non-Mutating Shape Previews
`Canvas` SHALL provide `preview_shape` and `copy_rgba_with_preview` parameterized by `ShapeKind` to render live `Line`, `Rect`, and `Ellipse` previews without mutating the underlying canvas pixels or `dirty` state.

#### Scenario: Shape preview leaves committed canvas untouched
- GIVEN a clean canvas and `ShapeKind::Line`, `ShapeKind::Rect`, or `ShapeKind::Ellipse`
- WHEN `preview_shape` or `copy_rgba_with_preview` is called
- THEN the returned output shows the previewed shape while the source canvas pixels and `is_dirty()` remain unchanged

### Requirement: Bounded Undo and Redo History
`History` SHALL retain up to `max_snapshots` combined undo/redo `Canvas` snapshots (`DEFAULT_MAX_SNAPSHOTS = 50`, resizable via `set_max_snapshots`) within a retained RGBA byte budget (`DEFAULT_MAX_HISTORY_BYTES`), drop oldest entries at capacity or byte budget, clear the chain when a snapshot exceeds the byte budget so undo/redo never skip over unrecorded edits, and restore dimensions and pixels on `undo` and `redo`.

#### Scenario: Redo stack clears on new edit after undo
- GIVEN a canvas where one edit was undone onto the redo stack
- WHEN `History::push` records a new edit
- THEN `can_redo()` becomes `false` and `undo` restores the latest pre-edit state

#### Scenario: Capacity truncation drops oldest snapshot
- GIVEN a `History` with capacity `N`
- WHEN `N + 1` snapshots are pushed
- THEN `undo_len()` stays `N` and the oldest snapshot is evicted

#### Scenario: Dynamic shrink and byte budget preserve contiguous history
- GIVEN a `History` with mixed undo/redo entries or a byte budget smaller than an oversized canvas edit
- WHEN `set_max_snapshots` shrinks capacity or `push`/`undo`/`redo` encounters a snapshot exceeding `max_bytes`
- THEN `undo_len() + redo_len()` stays within `max_snapshots`, `retained_bytes()` stays within `max_bytes`, and an unretainable snapshot clears the broken chain instead of allowing undo/redo to jump over missing edits

### Requirement: History Timeline Metadata and Jumps
`History` SHALL expose its retained states as an ordered timeline (`state_count`, `cursor`, `state_label`, `state_canvas`) where each edit carries the action label given to `push_labeled` (`push` records `Edit`), let `jump_to` move the cursor to any retained state by repeated undo/redo, and bump `revision` on every mutation; `Canvas::thumbnail` and `Canvas::diff_bounds` SHALL give a nearest-neighbor downscaled preview and the bounding box of pixels differing from another canvas.

#### Scenario: Labels follow their edits across undo, redo, and eviction
- GIVEN a `History` with edits pushed through `push_labeled` and `push`
- WHEN edits are undone, redone, evicted at capacity, or cleared by an oversized snapshot
- THEN `state_count()` is `undo_len() + redo_len() + 1`, `cursor()` is `undo_len()`, state `0` has no label, every later state reports the label of the edit that produced it, and `state_canvas` returns the retained snapshot or the current canvas at the cursor

#### Scenario: Jumping to a state replays undo or redo and stops at a broken chain
- GIVEN a `History` with several undo and redo states
- WHEN `jump_to` targets an earlier, later, current, or out-of-range index
- THEN the canvas matches the target state for retained indices even when the count or byte bounds evict other states along the way, the current index is a no-op returning `true`, an out-of-range index changes nothing and returns `false`, and a jump whose target is evicted mid-way returns `false` at the last state actually reached

#### Scenario: Thumbnails and diff bounds summarize snapshots
- GIVEN canvases of equal or different dimensions
- WHEN `thumbnail(max_side)` and `diff_bounds(&other)` run
- THEN the thumbnail keeps the aspect ratio with its longer side at most `max_side` (never upscaled, never zero), and `diff_bounds` returns `None` for identical canvases, the tight bounding rectangle of differing pixels for equal dimensions, and the full canvas rectangle when dimensions differ

### Requirement: Selection Geometry and Detached Pixel Buffer
`crust-core` SHALL provide a non-empty `SelectionRect` normalized and clamped to canvas bounds along with a `SelectionBuffer` holding a tightly packed RGBA8 pixel patch.

#### Scenario: Normalize and clamp reverse drag bounds
- GIVEN a `100x80` canvas and drag endpoints `(40, 50)` to `(10, 20)`
- WHEN `SelectionRect::from_points_clamped(start, end, 100, 80)` is called
- THEN it returns `Some(SelectionRect { x: 10, y: 20, width: 31, height: 31 })`

#### Scenario: Reject selection completely outside canvas
- GIVEN a `100x80` canvas and drag endpoints `(-20, -20)` to `(-1, -1)`
- WHEN `SelectionRect::from_points_clamped` is called
- THEN it returns `None`

### Requirement: Copy, Clear, Blit, and Crop Canvas Regions
`Canvas` SHALL provide `copy_region`, `clear_region`, `blit_region` (supporting negative or partially out-of-bounds offsets with safe clipping), and `crop` (shrinking or resizing to a `SelectionRect` while preserving pixels and marking `dirty`).

#### Scenario: Copy and clear a rectangular region
- GIVEN a canvas containing painted pixels inside a `SelectionRect`
- WHEN `copy_region(rect)` and `clear_region(rect, bg)` are executed
- THEN the returned `SelectionBuffer` preserves the original pixels and the canvas region is filled with `bg` and marked dirty

#### Scenario: Blit floating selection across canvas boundaries
- GIVEN a `SelectionBuffer` placed at an offset partially outside the canvas
- WHEN `blit_region(offset, &patch)` runs
- THEN only in-bounds pixels are written without panicking or out-of-bounds indexing and `is_dirty()` becomes `true`

#### Scenario: Clipped negative-origin placement geometry
- GIVEN a `4x4` canvas and a `4x4` patch placed at negative origin `(-2, 1)`
- WHEN `compute_placement_geometry(4, 4, 4, 4, Point::new(-2, 1))` runs
- THEN projected dimensions stay `(4, 4)`, `needs_expand` is `false`, and `bounds` clamps to `SelectionRect { x: 0, y: 1, width: 2, height: 3 }`

#### Scenario: Crop canvas to selection bounds
- GIVEN a canvas with distinct pixels inside `rect`
- WHEN `Canvas::crop(rect)` is called
- THEN canvas dimensions equal `(rect.width, rect.height)`, pixels match the selected sub-region, and `is_dirty()` becomes `true`

### Requirement: Non-Mutating Floating Selection Preview
`Canvas` SHALL provide `copy_rgba_with_selection_preview` to composite a floating `SelectionBuffer` at a target `Point` into an output RGBA buffer without mutating `self` or `self.is_dirty()`.

#### Scenario: Preview floating selection without dirtying canvas
- GIVEN a clean canvas and a floating `SelectionBuffer`
- WHEN `copy_rgba_with_selection_preview(&mut out, offset, &patch)` runs
- THEN `out` displays the composited patch while `self.as_rgba()` and `self.is_dirty()` remain unchanged

### Requirement: Pure-Rust Image Transformations on Canvas and Selection Buffers
`crust-core` SHALL provide `ImageTransform` (`Rotate90Cw`, `Rotate90Ccw`, `Rotate180`, `FlipHorizontal`, `FlipVertical`, `InvertColors`) via `Canvas::apply_transform` (with explicit convenience methods) and `SelectionBuffer::apply_transform`, preserving alpha on color inversion, updating dimensions on 90-degree rotations, handling odd/even rectangular and `1x1` dimensions, and marking mutated canvases dirty.

#### Scenario: 90-degree rotations swap dimensions and rotate pixel coordinates
- GIVEN a rectangular canvas of odd/even dimensions (such as `3x2`) with distinct corner pixels and a `1x1` edge-case canvas
- WHEN `rotate_90_cw()`, `rotate_90_ccw()`, or `rotate_180()` runs
- THEN 90-degree rotations produce dimensions `(height, width)`, applying CW then CCW (or four CW rotations) restores original pixels and dimensions, `1x1` dimensions stay `(1, 1)`, and `is_dirty()` becomes `true`

#### Scenario: Flips mirror along axes and invert preserves alpha
- GIVEN a `Canvas` or `SelectionBuffer` with RGBA pixels including non-255 alpha values
- WHEN `flip_horizontal()`, `flip_vertical()`, and `invert_colors()` run
- THEN flips mirror row/column pixels accurately (`flip` twice is identity) and `invert_colors()` transforms `(r, g, b, a)` to `(255 - r, 255 - g, 255 - b, a)`

### Requirement: Shift-Constrained Shape Endpoints
`crust-core` SHALL provide `constrain_shape_end(tool, start, end)` returning an endpoint whose horizontal and vertical spans from `start` both equal `max(|dx|, |dy|)` for `Rect` and `Ellipse`, the endpoint snapped to the nearest 45-degree direction for `Line`, and `end` unchanged for other tools, saturating at `i32` bounds without panicking.

#### Scenario: Rect and Ellipse endpoints form a square in the drag direction
- GIVEN `Tool::Rect` or `Tool::Ellipse`, a `start` point, and an `end` point in any quadrant, including a purely horizontal or vertical drag
- WHEN `constrain_shape_end` is called
- THEN both spans equal `max(|dx|, |dy|)`, each axis keeps the sign of its delta (a zero delta grows positive), and a zero-length drag returns `start`

#### Scenario: Line endpoint snaps to the nearest 45-degree increment
- GIVEN `Tool::Line` and drags in each of the eight compass directions and near the 22.5-degree boundaries
- WHEN `constrain_shape_end` is called
- THEN angles below 22.5 degrees snap horizontal, above 67.5 degrees snap vertical, others snap to a diagonal of span `max(|dx|, |dy|)`, and a zero-length drag returns `start`

#### Scenario: Non-shape tools and extreme coordinates are safe
- GIVEN a non-shape tool, or a shape drag whose constrained endpoint would exceed the `i32` range
- WHEN `constrain_shape_end` is called
- THEN non-shape tools return `end` unchanged and out-of-range coordinates saturate at `i32::MIN` or `i32::MAX`

### Requirement: Pure-Rust Bitmap Text Rasterization
`crust-core` SHALL provide `Tool::Text` and a built-in 5x8 bitmap font covering printable ASCII with a box fallback glyph, where `Canvas::draw_text` rasterizes text in one color at a font size clamped to `8..=128` px and rounded down to a multiple of `8`, clips to the canvas, treats `\n` as a line break, and returns whether any pixel was written, using no C library or new dependency.

#### Scenario: Glyphs rasterize as crisp scaled blocks
- GIVEN a white canvas and the text `"A"` at font sizes `8` and `16`
- WHEN `draw_text(origin, "A", Color::BLACK, size)` runs
- THEN each lit font pixel becomes a `scale x scale` black block at the origin (`scale = size / 8`), unlit pixels stay white, and the call returns `true` with `is_dirty()` set

#### Scenario: Font size normalization and text extents
- GIVEN font sizes below `8`, above `128`, or not a multiple of `8`, and empty, single-line, and multi-line strings
- WHEN `font_scale`, `normalize_font_size`, and `text_extent` are called
- THEN sizes clamp and round down to a multiple of `8`, an empty string measures `(0, 0)`, and extents grow by `6 * scale` per character and `10 * scale` per extra line

#### Scenario: Blank, unknown, and off-canvas text is safe
- GIVEN whitespace-only text, a non-ASCII character, or an origin at `i32::MIN` / `i32::MAX` or partly outside the canvas
- WHEN `draw_text` runs
- THEN whitespace writes nothing and returns `false` leaving the canvas clean, the unknown character draws the box glyph, and off-canvas glyph pixels are clipped without panicking in bounded time

### Requirement: Non-Mutating Text Preview
`Canvas` SHALL provide `copy_rgba_with_text_preview` writing the canvas pixels plus the rasterized text into a reusable output buffer, producing exactly the pixels `draw_text` would commit, without mutating the canvas pixels or `is_dirty()`.

#### Scenario: Text preview equals the committed raster
- GIVEN a clean canvas and a text, origin, color, and font size
- WHEN `copy_rgba_with_text_preview` fills a buffer and `draw_text` later runs on a clone with the same arguments
- THEN the buffer equals the clone's pixels while the original canvas pixels and `is_dirty()` remain unchanged

### Requirement: Shared Release Version Resolution
`crust-core` SHALL export `crust_core::version::release_version()` returning build-time `CRUST_RELEASE_TAG` (trimmed, stripped of one leading `v`/`V`) or falling back to `CARGO_PKG_VERSION` (with `build.rs` `rerun-if-env-changed=CRUST_RELEASE_TAG`), plus canonical title formatting helpers `format_window_title(document_name, is_dirty)` and `format_window_title_with_version(document_name, is_dirty, version)` producing `<doc>[*] - Crust v<version>`.

#### Scenario: Release tag normalization and fallback
- GIVEN raw release tag strings with leading `v`, leading `V`, surrounding whitespace, empty strings, or unset `CRUST_RELEASE_TAG`
- WHEN `crust_core::version` resolves the version string
- THEN a single leading `v`/`V` is stripped after trimming, and blank or unset values fall back to `CARGO_PKG_VERSION`

#### Scenario: Canonical versioned window title formatting
- GIVEN a document name (`Untitled`, `sprite.png`, empty, or a whitespace-only Unix filename), a clean or dirty flag, and an already-resolved version string (including one starting with `v` from `CRUST_RELEASE_TAG=vv1.2.3`)
- WHEN `format_window_title` or `format_window_title_with_version` formats the title
- THEN empty names fall back to `Untitled`, non-empty basenames (including whitespace-only filenames) are preserved verbatim, `*` is appended only when dirty, and the resolved version is interpolated unchanged after `Crust v` without double-stripping a leading `v`
