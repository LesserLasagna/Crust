# Design: Rectangular Selection

## Overview

Rectangular selection splits cleanly between pure pixel operations in
`crust-core` and interactive state-machine transitions in `crust-app`'s
headless-testable `PaintAppState`. Zero external crates are added, keeping
`deny.toml` unchanged and `scripts/in-container just gate` offline-clean.

## Architecture & Public Types

### `crates/crust-core/src/selection.rs` (re-exported in `lib.rs`)

- `SelectionRect { pub x: u32, pub y: u32, pub width: u32, pub height: u32 }`:
  - `SelectionRect::new(x, y, width, height) -> Option<Self>` (rejects `0` width/height).
  - `SelectionRect::from_points_clamped(start: Point, end: Point, canvas_w: u32, canvas_h: u32) -> Option<Self>`:
    normalizes `(min_x..=max_x, min_y..=max_y)` in `i64`, intersects with
    `[0, canvas_w) x [0, canvas_h)`, and returns `None` when empty.
  - `SelectionRect::contains(&self, point: Point) -> bool`.
- `SelectionBuffer { width: u32, height: u32, pixels: Vec<u8> }`:
  - Validates `pixels.len() == width * height * 4` via checked arithmetic.
- Methods on `Canvas`:
  - `copy_region(&self, rect: SelectionRect) -> Option<SelectionBuffer>`
  - `clear_region(&mut self, rect: SelectionRect, fill: Color) -> bool`
  - `blit_region(&mut self, top_left: Point, patch: &SelectionBuffer) -> bool`
  - `crop(&mut self, rect: SelectionRect) -> Result<(), CanvasError>`
  - `copy_rgba_with_selection_preview(&self, out: &mut Vec<u8>, top_left: Point, patch: &SelectionBuffer)`

All pixel indexing uses `.get()`, `.get_mut()`, and `.copy_from_slice()` on
validated row sub-slices (`Cargo.lints.toml`: `unsafe_code = "forbid"`,
`indexing_slicing = "warn"`).

### `crates/crust-app/src/state.rs` & `app.rs`

- Extend `crust_core::Tool` with `Tool::Select` (shortcut `S`).
- Add `ActiveSelection`:
  - `bounds: SelectionRect`
  - `floating: Option<FloatingSelection>` (`origin_snapshot: Option<Canvas>`, `patch: SelectionBuffer`, `offset: Point`)
- Extend `PaintAppState`:
  - `selection: Option<ActiveSelection>`
  - `clipboard: Option<SelectionBuffer>`
  - Methods: `cut_selection()`, `copy_selection()`, `paste_selection()`,
    `delete_selection()`, `crop_to_selection()`, `commit_floating_selection()`.
  - `display_rgba()` composites floating selection preview via
    `copy_rgba_with_selection_preview` when floating.
- Extend `ShortcutCommand`: `Cut`, `Copy`, `Paste`, `DeleteSelection`,
  `ConfirmSelection` (`Enter`), plus `Tool::Select` (`S`).
- Render dashed contrasting rectangle outline in `app.rs` viewport over the
  active selection bounds (mapped through `zoom`).

## Testing & Coverage Strategy (`>= 90%`)

- Unit tests in `crust-core/src/selection.rs`: clamping, out-of-bounds `None`,
  `copy_region`, `clear_region`, clipped `blit_region`, `crop`, and non-mutating
  `copy_rgba_with_selection_preview`.
- Unit tests in `crust-app/src/state.rs`: select drag, move lift + commit,
  `Escape` cancel restoring pre-move canvas, `Cut`/`Copy`/`Paste`/`Delete`/`Crop`
  with `Undo`/`Redo`, and modal shortcut suppression.
- Headless `egui` frame test in `app.rs` rendering an active selection overlay.
