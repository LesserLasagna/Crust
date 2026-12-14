# Technical Specification: WI-002 — Headless Pixel Canvas, Drawing Tools, and Undo/Redo Core

- **Work Item**: [WI-002](../../factory/work-items/WI-002-canvas-core.md)
- **Crate**: `crust-core` (`crates/crust-core`)
- **Target Branch**: `feat/canvas-core`
- **External Dependencies**: None (`std` only)

## 1. Triage Summary

- **Affected crate**: `crust-core`.
- **Dependencies & `deny.toml` impact**: Zero external crates. No `Cargo.lock` or `deny.toml` changes required.
- **Lint & Gate constraints (`Cargo.lints.toml`)**:
  - `unsafe_code = "forbid"`
  - `missing_docs = "warn"` and `RUSTDOCFLAGS="-D warnings"` (every `pub` item, variant, and field must have doc comments; every fallible `pub` function must have an `# Errors` section)
  - `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `dbg_macro`, `print_stdout`, `print_stderr`, `unwrap_in_result` are `deny`
  - `indexing_slicing = "warn"` (with `-D warnings` in `just gate`, unchecked `[i]` / `[a..b]` indexing/slicing is forbidden in non-test code; use `.get()`, `.get_mut()`, `.chunks_exact()`, `.chunks_exact_mut()`, or `.copy_from_slice()` on validated sub-slices)
  - `clippy::pedantic` and `clippy::nursery` are `warn` (`#[must_use]` on pure getters/constructors, `const fn` where valid, no lossy `as` casts without safe conversion)
  - Workspace line coverage floor: `>= 90%` via `cargo llvm-cov nextest`.

## 2. Module Layout

Organize `crates/crust-core/src/` into focused modules re-exported cleanly from `lib.rs`:

- `color.rs`: `Color`, named color constants, `PALETTE_16`.
- `canvas.rs`: `Point`, `CanvasError`, `Canvas`.
- `tools.rs`: `Tool`, `StrokeStyle`, rasterization methods on `Canvas` (brush stamps, Bresenham lines, rects, ellipses, iterative scanline flood fill, eyedropper, live preview).
- `history.rs`: `DEFAULT_MAX_SNAPSHOTS`, `History`.
- `lib.rs`: crate docs, `pub mod` declarations, and top-level re-exports (`Color`, `PALETTE_16`, `Point`, `Canvas`, `CanvasError`, `Tool`, `StrokeStyle`, `History`, `DEFAULT_MAX_SNAPSHOTS`).

Keep `crust_core::crate_name()` only if still needed by existing smoke tests, or update `crust-app` bootstrap smoke call in `WI-004` (keep `crate_name()` during `WI-002` so `crust-app` continues compiling untouched).

## 3. Public API Specification

### 3.1 `Color` and `PALETTE_16` (`color.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const DARK_GRAY: Self = Self::rgb(128, 128, 128);
    pub const LIGHT_GRAY: Self = Self::rgb(192, 192, 192);
    pub const RED: Self = Self::rgb(255, 0, 0);
    pub const GREEN: Self = Self::rgb(0, 255, 0);
    pub const BLUE: Self = Self::rgb(0, 0, 255);
    pub const YELLOW: Self = Self::rgb(255, 255, 0);
    pub const CYAN: Self = Self::rgb(0, 255, 255);
    pub const MAGENTA: Self = Self::rgb(255, 0, 255);

    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self;

    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self;

    #[must_use]
    pub const fn to_rgba_bytes(self) -> [u8; 4];

    #[must_use]
    pub const fn from_rgba_bytes(bytes: [u8; 4]) -> Self;
}

/// Classic 16-color Paint palette (8 dark/base tones + 8 bright tones).
pub const PALETTE_16: [Color; 16] = [
    Color::BLACK,
    Color::DARK_GRAY,
    Color::rgb(128, 0, 0),
    Color::rgb(128, 128, 0),
    Color::rgb(0, 128, 0),
    Color::rgb(0, 128, 128),
    Color::rgb(0, 0, 128),
    Color::rgb(128, 0, 128),
    Color::WHITE,
    Color::LIGHT_GRAY,
    Color::RED,
    Color::YELLOW,
    Color::GREEN,
    Color::CYAN,
    Color::BLUE,
    Color::MAGENTA,
];
```

### 3.2 `Point`, `CanvasError`, and `Canvas` (`canvas.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    #[must_use]
    pub const fn new(x: i32, y: i32) -> Self;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanvasError {
    /// Width or height is zero.
    ZeroDimension { width: u32, height: u32 },
    /// Pixel count or RGBA byte length overflows `u32` or `usize`.
    DimensionsOverflow { width: u32, height: u32 },
    /// Provided RGBA buffer length does not match `width * height * 4`.
    BufferLengthMismatch { expected: usize, actual: usize },
}
```

`CanvasError` implements `std::fmt::Display` and `std::error::Error`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    dirty: bool,
}

impl Canvas {
    /// Creates a new canvas filled with `fill` (`is_dirty() == false`).
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`] if `width == 0` or `height == 0`,
    /// or [`CanvasError::DimensionsOverflow`] if `width * height * 4` overflows.
    pub fn new(width: u32, height: u32, fill: Color) -> Result<Self, CanvasError>;

    /// Constructs a canvas from an existing tightly-packed RGBA8 buffer (`is_dirty() == false`).
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`], [`CanvasError::DimensionsOverflow`], or
    /// [`CanvasError::BufferLengthMismatch`] if `pixels.len() != width * height * 4`.
    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, CanvasError>;

    #[must_use]
    pub const fn width(&self) -> u32;

    #[must_use]
    pub const fn height(&self) -> u32;

    #[must_use]
    pub const fn is_dirty(&self) -> bool;

    pub const fn mark_clean(&mut self);

    pub const fn mark_dirty(&mut self);

    #[must_use]
    pub fn as_rgba(&self) -> &[u8];

    #[must_use]
    pub fn in_bounds(&self, x: i32, y: i32) -> bool;

    #[must_use]
    pub fn get_pixel(&self, x: i32, y: i32) -> Option<Color>;

    /// Sets the pixel at `(x, y)` if in bounds; returns `true` if modified.
    /// Out-of-bounds coordinates are a no-op (`false`) and leave `dirty` unchanged.
    pub fn set_pixel(&mut self, x: i32, y: i32, color: Color) -> bool;

    /// Fills every pixel with `color` and marks the canvas dirty.
    pub fn clear(&mut self, color: Color);

    /// Resizes the canvas, preserving overlapping top-left pixels and filling
    /// newly exposed regions with `fill`. No-op (leaves `dirty` unchanged) if
    /// dimensions are identical.
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`] or [`CanvasError::DimensionsOverflow`]
    /// if the new dimensions are invalid.
    pub fn resize(
        &mut self,
        new_width: u32,
        new_height: u32,
        fill: Color,
    ) -> Result<(), CanvasError>;
}
```

#### Invariants on `Canvas`

1. `width > 0` and `height > 0` always.
2. `pixels.len() == (width as usize) * (height as usize) * 4` always, validated using checked arithmetic:
   `width.checked_mul(height).and_then(|px| px.checked_mul(4)).and_then(|b| usize::try_from(b).ok())`.
3. Every pixel lookup/write computes the byte offset via checked `usize` arithmetic and accesses `pixels` exclusively via `.get(...)` / `.get_mut(...)` / `.chunks_exact_mut(4)`—never raw `[i]`.
4. Row copies in `resize` iterate `0..copy_h` using bounded `.get(...)` and `.get_mut(...)` sub-slices of length `copy_w * 4` with `.copy_from_slice(...)`.

### 3.3 Tools & Rasterization (`tools.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tool {
    #[default]
    Pencil,
    Eraser,
    Fill,
    Line,
    Rect,
    Ellipse,
    Eyedropper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StrokeStyle {
    pub size: u16,
    pub filled: bool,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self { size: 1, filled: false }
    }
}

impl StrokeStyle {
    #[must_use]
    pub const fn new(size: u16, filled: bool) -> Self;

    /// Returns `self.size` clamped to at least `1`.
    #[must_use]
    pub const fn effective_size(self) -> u16;
}
```

Methods added to `Canvas`:

```rust
impl Canvas {
    /// Rasterizes a circular brush stamp of diameter `size.max(1)` centered at `center`.
    pub fn draw_brush_stamp(&mut self, center: Point, color: Color, size: u16);

    /// Rasterizes a continuous stroke of circular brush stamps from `from` to `to`
    /// using Bresenham's line algorithm so fast pointer moves never leave gaps.
    pub fn draw_line(&mut self, from: Point, to: Point, color: Color, style: StrokeStyle);

    /// Draws an axis-aligned rectangle between `start` and `end` (any drag direction).
    /// When `style.filled` is `true`, fills the interior; otherwise strokes the 4 edges
    /// using `style`.
    pub fn draw_rect(&mut self, start: Point, end: Point, color: Color, style: StrokeStyle);

    /// Draws an ellipse inscribed in the bounding box `[start, end]` (any drag direction).
    /// When `style.filled` is `true`, fills the interior; otherwise strokes the perimeter
    /// using `style`.
    pub fn draw_ellipse(&mut self, start: Point, end: Point, color: Color, style: StrokeStyle);

    /// Iterative scanline flood fill starting at `origin`.
    /// Returns `true` if any pixels were changed (marks `dirty`), or `false` if
    /// `origin` is out of bounds or already equals `replacement`.
    pub fn flood_fill(&mut self, origin: Point, replacement: Color) -> bool;

    /// Reads the color at `point`, returning `None` if out of bounds.
    #[must_use]
    pub fn pick_color(&self, point: Point) -> Option<Color>;

    /// Returns a cloned canvas with a live shape preview (`Line`, `Rect`, `Ellipse`)
    /// drawn without mutating `self` or `self.is_dirty()`. Other tools return a
    /// plain clone of `self`.
    #[must_use]
    pub fn preview_shape(
        &self,
        tool: Tool,
        start: Point,
        end: Point,
        color: Color,
        style: StrokeStyle,
    ) -> Self;

    /// Writes `self.as_rgba()` into `out`, applying any live shape preview
    /// (`Line`, `Rect`, `Ellipse`) without mutating `self` and reusing `out`'s buffer.
    pub fn copy_rgba_with_preview(
        &self,
        out: &mut Vec<u8>,
        tool: Tool,
        start: Point,
        end: Point,
        color: Color,
        style: StrokeStyle,
    );
}
```

#### Rasterization & Edge-Case Rules

1. **Brush Stamp (`draw_brush_stamp`)**:
   - Let `d = i64::from(size.max(1))`. If `d == 1`, call `set_pixel(center.x, center.y, color)`.
   - For `d > 1`: `min_off = -((d - 1) / 2)`, `max_off = d / 2`, `parity = (d - 1) % 2`.
   - Early-exit in `O(1)` if the stamp bounding box does not intersect `[0, width) x [0, height)`.
   - For `(dx, dy)` in `(min_off..=max_off) x (min_off..=max_off)`:
     `ux = 2 * dx - parity`, `uy = 2 * dy - parity`; paint `(center.x + dx, center.y + dy)` if `ux * ux + uy * uy <= d * d` (all in `i64`, then safely converted via `i32::try_from` before `set_pixel`).
2. **Line (`draw_line`)**:
   - Use `i64` arithmetic so `(to.x - from.x)` never overflows `i32`.
   - Early-reject or clip segments with Liang-Barsky (or Cohen-Sutherland) against the canvas bounding box padded by `i64::from(style.effective_size())` before stepping Bresenham, guaranteeing `O(width + height + size^2)` runtime even for extreme coordinates like `(i32::MIN, i32::MIN)..(i32::MAX, i32::MAX)`.
3. **Rect (`draw_rect`)**:
   - Normalize `min_x..=max_x`, `min_y..=max_y` in `i64`.
   - Filled: clamp loop bounds directly to `[0, width - 1]` and `[0, height - 1]` so huge coordinates finish in `O(visible_area)` and never hang.
   - Outline: if `min_x == max_x && min_y == max_y`, call `draw_brush_stamp`; otherwise draw top, bottom, left, right edges via `draw_line`.
4. **Ellipse (`draw_ellipse`)**:
   - Normalize `min_x..=max_x`, `min_y..=max_y` in `i64`.
   - Early-exit in `O(1)` if the bounding box padded by `style.effective_size()` does not intersect `[0, width) x [0, height)`.
   - Degenerate 1-pixel or 1-row/1-column box: delegate to `draw_brush_stamp` (or `set_pixel` when `filled`) / `draw_line`.
   - Filled (`w >= 2 && h >= 2`): clip iteration to `[0, width - 1] x [0, height - 1]`, let `cx = min_x + max_x`, `cy = min_y + max_y`, `a = max_x - min_x`, `b = max_y - min_y` in `i128`; pixel `(x, y)` is inside iff `(2 * x - cx)^2 * b^2 + (2 * y - cy)^2 * a^2 <= a^2 * b^2`.
   - Outline (`w >= 2 && h >= 2`): use an integer midpoint / bounding-box ellipse perimeter algorithm (e.g., Zingl's integer ellipse algorithm in `i64`/`i128`) stamping `draw_brush_stamp(..., color, style.size)` at each perimeter pixel. Clamp huge off-screen bounding boxes cleanly so execution time stays bounded.
5. **Flood Fill (`flood_fill`)**:
   - Iterative only (zero recursion; use a `Vec` span/seed stack or `VecDeque<Point>`).
   - Must check `target == replacement` upfront and return `false` immediately without modifying `dirty`.
   - Paint pixels as they are queued/scanned so each pixel in the target component is visited at most once (`O(width * height)` worst-case).
6. **Preview Helpers**:
   - Never mutate `self` or `self.dirty`.
   - Only `Tool::Line`, `Tool::Rect`, and `Tool::Ellipse` render a preview; `Pencil`, `Eraser`, `Fill`, and `Eyedropper` return an unmodified copy.

### 3.4 Bounded Undo/Redo History (`history.rs`)

```rust
/// Default maximum number of undo snapshots retained by [`History`].
pub const DEFAULT_MAX_SNAPSHOTS: usize = 50;

#[derive(Debug, Clone)]
pub struct History {
    max_snapshots: usize,
    undo_stack: VecDeque<Canvas>,
    redo_stack: VecDeque<Canvas>,
}

impl Default for History {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_SNAPSHOTS)
    }
}

impl History {
    #[must_use]
    pub const fn new(max_snapshots: usize) -> Self;

    #[must_use]
    pub const fn max_snapshots(&self) -> usize;

    #[must_use]
    pub fn can_undo(&self) -> bool;

    #[must_use]
    pub fn can_redo(&self) -> bool;

    #[must_use]
    pub fn undo_len(&self) -> usize;

    #[must_use]
    pub fn redo_len(&self) -> usize;

    /// Records a pre-edit snapshot and clears the redo stack.
    /// If `max_snapshots == 0`, this is a no-op (still clears `redo_stack`).
    /// When at capacity, drops the oldest undo snapshot first.
    pub fn push(&mut self, snapshot: &Canvas);

    /// Restores the most recent undo snapshot into `current`, pushing `current`
    /// onto the redo stack. Returns `false` if the undo stack is empty.
    pub fn undo(&mut self, current: &mut Canvas) -> bool;

    /// Re-applies the most recent redo snapshot into `current`, pushing `current`
    /// onto the undo stack. Returns `false` if the redo stack is empty.
    pub fn redo(&mut self, current: &mut Canvas) -> bool;

    /// Clears both undo and redo stacks (called on New or Load).
    pub fn clear(&mut self);
}
```

#### Invariants on `History`

1. `undo_stack.len() <= max_snapshots` always.
2. `push` always clears `redo_stack`.
3. `undo` and `redo` preserve `Canvas` dimensions as well as pixels and `dirty` state, enabling full undo/redo across `resize` and `clear`.

## 4. Required Unit & Integration Tests

Tests must verify all normal paths, error variants, and edge cases to maintain `>= 90%` line coverage:

1. **Color & Palette**: `rgba`/`rgb`/byte round-trips, `PALETTE_16` uniqueness and length (16).
2. **Canvas Construction & Pixels**:
   - Reject `0` width, `0` height, `0x0`, and `u32::MAX` overflow (`ZeroDimension`, `DimensionsOverflow`).
   - `from_rgba` mismatch (`BufferLengthMismatch`) and valid construction (`is_dirty() == false`).
   - `1x1` canvas `get_pixel`, `set_pixel`, `in_bounds`, out-of-bounds negative and `>= dim` no-ops (leaving `dirty == false`), `clear` marking `dirty == true`, `mark_clean` / `mark_dirty`.
   - `resize`: growing preserves top-left and fills new area; shrinking crops; same-size resize leaves `dirty` unchanged; invalid `0` or overflowing resize returns `Err` leaving original canvas intact.
   - `Display` formatting on all `CanvasError` variants.
3. **Tools & Rasterization**:
   - `StrokeStyle::new(0, false)` clamps `size` to `1`; `effective_size()` clamps `0` to `1`.
   - `draw_brush_stamp` for `size = 1`, `2`, `3`, `5` (symmetry, center painted, off-screen early return).
   - `draw_line`: horizontal, vertical, diagonal, reverse direction, gap-free continuity with `size = 3`, clipped extreme coordinates (`i32::MIN..i32::MAX`) terminating cleanly.
   - `draw_rect`: outline (`filled: false`) and filled (`filled: true`), normal & reverse drag (`start > end`), `1x1` degenerate rect, partially/fully off-canvas rect.
   - `draw_ellipse`: outline and filled, odd and even dimensions, reverse drag, `1x1` and `1xN`/`Nx1` degenerate cases, off-canvas early exit.
   - `flood_fill`: bounded enclosed region stops at boundary color; full-canvas fill on large (e.g., `256x256`) canvas without stack overflow; out-of-bounds returns `false`; `target == replacement` returns `false` and keeps `dirty` unchanged.
   - `pick_color`: in-bounds returns exact color, out-of-bounds returns `None`.
   - `preview_shape` and `copy_rgba_with_preview`: previews `Line`/`Rect`/`Ellipse` without mutating `self` or `dirty`; `Pencil`/`Fill` leave buffer unchanged.
4. **History**:
   - Empty `undo`/`redo` return `false`.
   - `push` + `undo` + `redo` round-trip including across `resize`.
   - Redo stack cleared when `push` occurs after `undo`.
   - Capacity truncation at `DEFAULT_MAX_SNAPSHOTS` (50) and small custom capacity (`3`) drops oldest snapshot while keeping newest.
   - `max_snapshots == 0` no-op behavior; `clear` empties both stacks.
