# Proposal: Image Transformations (Rotate, Flip, Invert)

## Why

GitHub issue `#2` calls for classic Paint image transformations in Crust (`crates/crust-core` and `crates/crust-app`): rotating by 90 degrees clockwise/counter-clockwise or 180 degrees, flipping horizontally or vertically, and inverting RGB colors while preserving alpha.

## What Changes

- Add pure-Rust RGBA8 image transformations (`ImageTransform`) in `crates/crust-core`:
  - Rotate `90° CW`, `90° CCW`, and `180°` (updating dimensions on 90-degree rotations).
  - Flip `Horizontal` and `Vertical`.
  - Invert RGB channels (`255 - c`) while leaving the alpha channel unchanged.
  - Apply uniformly to both `Canvas` and `SelectionBuffer`, marking mutated canvases dirty.
- Expose all six transformations in `crates/crust-app`:
  - Add an `Image` top-level menu (`File | Edit | Image | View`) with all six actions.
  - Dispatch transforms through `PaintAppState::apply_transform`:
    - When no selection is active: push a pre-edit snapshot onto `History` (preserving dimensions and pixels for `Undo`/`Redo`) and transform the whole canvas.
    - When a selection is active: lift stationary selection into `FloatingSelection` (clearing origin with `secondary_color` and capturing `origin_snapshot`) or update the floating patch directly, transform the selection pixels, and update clamped selection bounds so committing pushes one undoable edit and `Escape` restores pre-move state.

## Out of Scope

- Arbitrary-angle rotations or bilinear resampling.
- Adding new Cargo dependencies.
