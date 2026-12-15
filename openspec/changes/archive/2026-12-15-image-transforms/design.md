# Design: Image Transformations (Rotate, Flip, Invert)

## Core Engine (`crates/crust-core`)

### Module Organization

Add `crates/crust-core/src/transforms.rs` (`pub mod transforms;` in `crates/crust-core/src/lib.rs`, re-exporting `ImageTransform`):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageTransform {
    Rotate90Cw,
    Rotate90Ccw,
    Rotate180,
    FlipHorizontal,
    FlipVertical,
    InvertColors,
}
```

### Bounds-Safe RGBA8 Buffer Transform

Implement one shared pure-Rust helper operating on `(width: u32, height: u32, rgba: &[u8]) -> Option<(u32, u32, Vec<u8>)>` (without unchecked slice indexing or `unwrap`/`expect`/`panic`):
- For `InvertColors`: iterate RGBA 4-byte chunks, setting `[255 - r, 255 - g, 255 - b, a]` while preserving `a`.
- For `FlipHorizontal`, `FlipVertical`, `Rotate180`, `Rotate90Cw`, `Rotate90Ccw`: allocate output buffer of identical byte length; `Rotate90Cw` and `Rotate90Ccw` swap `(width, height)` to `(height, width)` cleanly.
  - `Rotate90Cw`: `(x, y) -> (height - 1 - y, x)`
  - `Rotate90Ccw`: `(x, y) -> (y, width - 1 - x)`
  - `Rotate180`: `(x, y) -> (width - 1 - x, height - 1 - y)`
  - `FlipHorizontal`: `(x, y) -> (width - 1 - x, y)`
  - `FlipVertical`: `(x, y) -> (x, height - 1 - y)`

Expose `Canvas::apply_transform(&mut self, transform: ImageTransform)` plus convenience methods (`rotate_90_cw`, `rotate_90_ccw`, `rotate_180`, `flip_horizontal`, `flip_vertical`, `invert_colors`) via `pub(crate)` buffer replacement helpers in `canvas.rs`, marking `self.dirty = true`. Expose `SelectionBuffer::apply_transform(&mut self, transform: ImageTransform)` via a `pub(crate)` helper in `selection.rs`.

## Application State & UI (`crates/crust-app`)

### State Module (`crates/crust-app/src/state/transforms.rs`)

Because `crates/crust-app/src/state.rs` is already 1413 lines (near the 1500-line per-file limit enforced by `cargo xtask check`), implement `PaintAppState::apply_transform(&mut self, transform: ImageTransform)` inside `crates/crust-app/src/state/transforms.rs` (`mod transforms;` in `state.rs`):
- Cancel any active drag preview (`self.cancel_stroke()`).
- If `self.selection.is_some()`:
  - If the selection is stationary (`floating.is_none()`), clone `origin_snapshot = self.canvas.clone()`, copy the patch via `self.canvas.copy_region(bounds)`, clear the origin region with `self.secondary_color`, and create `FloatingSelection`.
  - Apply `floating.patch.apply_transform(transform)`.
  - Recompute clamped `active.bounds` from `floating.offset` and the updated patch dimensions (`width`, `height`), mark `self.texture_dirty = true`, and update `self.status_message`.
- If no selection is active:
  - Push `&self.canvas` onto `self.history`.
  - Call `self.canvas.apply_transform(transform)`.
  - Set `self.texture_dirty = true` and update `self.status_message`.

### `Image` Menu (`crates/crust-app/src/app.rs`)

Add `ui_image_menu(&mut self, ui: &mut egui::Ui)` next to `File` and `Edit` in `ui_menu_bar`:
- `Rotate 90° CW`
- `Rotate 90° CCW`
- `Rotate 180°`
- separator
- `Flip Horizontal`
- `Flip Vertical`
- separator
- `Invert Colors`
