# Design: Shift Constraints for Shape Tools

## Core Math (`crates/crust-core/src/constrain.rs`)

Add a new module (`pub mod constrain;` in `lib.rs`, re-exporting `constrain_shape_end`) so `tools.rs` stays focused on rasterization:

```rust
#[must_use]
pub fn constrain_shape_end(tool: Tool, start: Point, end: Point) -> Point;
```

All arithmetic runs in `i64`/`i128` on `dx = end.x - start.x` and `dy = end.y - start.y`, so no intermediate value overflows.

- `Tool::Rect` / `Tool::Ellipse` (square): `span = max(|dx|, |dy|)`. Each axis moves `span` away from `start` in the sign of its delta; a zero delta counts as positive, so a purely horizontal or vertical drag still grows a square (down or right). A zero-length drag returns `start`.
- `Tool::Line` (45-degree snap), with `s = |dx| + |dy|`:
  - horizontal when `s² < 2·dx²` (the angle is below 22.5°): returns `(end.x, start.y)`;
  - vertical when `s² < 2·dy²` (the angle is above 67.5°): returns `(start.x, end.y)`;
  - otherwise diagonal: `span = max(|dx|, |dy|)` along both axes in the drag direction.
  The comparison is exact in integers (`tan 22.5° = √2 - 1`, which is irrational), so no tie exists for a non-zero delta. A zero-length drag returns `start`.
- Other tools return `end` unchanged.
- A constrained coordinate that would leave the `i32` range saturates at `i32::MIN` / `i32::MAX`. The application maps pointer positions within `±1e8`, so real drags never saturate.

No `unsafe`, `unwrap`, `expect`, panics, or slice indexing.

## Application State (`crates/crust-app`)

- New field `PaintAppState::constrain_shapes: bool` (default `false`).
- New module `crates/crust-app/src/state/constrain.rs` (keeps `state.rs` below the 1500-line limit):
  - `set_shape_constraint(&mut self, held: bool) -> bool` stores the modifier and returns `true` (also setting `texture_dirty`) when the value changed during an active `DragState::Shape`, so the preview refreshes without pointer movement.
  - `shape_end(&self, tool, start, current) -> Point` returns `constrain_shape_end(tool, start, current)` when `constrain_shapes` is set, otherwise `current`.
- `display_rgba()` and `end_stroke()` both resolve the endpoint through `shape_end`, so the preview and the committed shape are identical. `DragState::Shape.current` keeps the raw pointer position, so releasing `Shift` mid-drag restores the free shape.

## Viewport Wiring (`crates/crust-app/src/app.rs`)

`handle_viewport_pointer` reads `modifiers.shift` from the egui input each frame and calls `set_shape_constraint` before dispatching pointer events; when it reports a change it requests a repaint.

## Tests

- `constrain.rs` unit tests: squares in all four drag quadrants, zero-delta axes, zero-length drags, line snapping in all eight directions plus near-boundary angles, non-shape passthrough, and `i32` saturation.
- `state/tests/constrain.rs`: preview and commit match for `Rect`, `Ellipse`, and `Line` with `Shift`, no constraint without `Shift`, and toggling `Shift` mid-drag.
- `app.rs` headless test: a pointer drag with `Modifiers::SHIFT` through the real `render_ui` commits a square.
