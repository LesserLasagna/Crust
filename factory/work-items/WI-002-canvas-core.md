# WI-002: Headless Pixel Canvas, Drawing Tools, and Undo/Redo Core

- **Status**: `done`
- **Crates**: `crust-core`
- **Branch / Commit**: `feat/canvas-core` (`2ea98d3`, fast-forwarded to `main`)

## Scope
Implement the pure-Rust headless painting engine in `crust-core` with zero GUI
dependencies so all raster logic is fast, deterministic, and thoroughly unit-tested.

## Requirements
1. **Color & Palette**:
   - `Color { r: u8, g: u8, b: u8, a: u8 }` with named constants (`BLACK`, `WHITE`,
     `TRANSPARENT`, etc.) and classic 16-color Paint `PALETTE_16`.
2. **Canvas**:
   - Dimensions `(width: u32, height: u32)` with validation (reject `0` dimensions
     or overflow) and RGBA byte buffer (`Vec<u8>`), `get_pixel`, `set_pixel`,
     `clear(color)`, `resize(new_w, new_h, fill_color)` preserving overlapping top-left pixels,
     and `as_rgba(&self) -> &[u8]`.
   - `dirty: bool` tracking (set on mutation, resettable on save/new).
3. **Tools & Rasterization**:
   - `Tool` enum: `Pencil`, `Eraser`, `Fill`, `Line`, `Rect`, `Ellipse`, `Eyedropper`.
   - `StrokeStyle` / parameters: `size: u16` (clamped `>= 1`), `filled: bool` for
     `Rect` and `Ellipse`.
   - Rasterize circular brush stamps along Bresenham line segments for smooth
     `Pencil`, `Eraser`, and `Line` strokes (so fast pointer movement never leaves gaps).
   - `Rect` (outline or filled) and `Ellipse` (midpoint/bounding-box outline or filled)
     supporting arbitrary drag direction (start > end).
   - Iterative scanline/BFS `flood_fill` (no recursion, safe on large canvases,
     no-op if target color equals replacement color).
   - `pick_color(x, y)` for `Eyedropper`.
   - Shape preview helper (`preview_overlay` or drawing onto a cloned/scratch buffer)
     so UI can show live shape previews without mutating committed canvas state.
4. **Bounded Undo/Redo History**:
   - `History` (default max 50 snapshots) pushing pre-stroke snapshots,
     supporting `undo`, `redo`, `can_undo`, `can_redo`, clearing redo stack on
     new edit, and resetting on new/load canvas.

## Acceptance Criteria
- [x] All public types and functions documented (`missing_docs` clean).
- [x] Zero `unsafe`, zero panics/unwraps/unchecked indexing in non-test code.
- [x] Unit tests cover every tool, edge cases (out-of-bounds, 1x1 canvas, reverse
      drag, flood fill boundary, undo/redo capacity & truncation, resize).
- [x] `scripts/in-container just gate` passes cleanly.
