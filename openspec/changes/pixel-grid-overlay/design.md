# Design: Pixel Grid Overlay at High Zoom

## Application State (`crates/crust-app/src/state/pixel_grid.rs`)

New module, which keeps `state.rs` below the 1500-line limit:

```rust
/// Minimum viewport zoom (`400%`) at which the pixel grid is drawn.
pub(crate) const PIXEL_GRID_MIN_ZOOM: f32 = 4.0;

impl PaintAppState {
    /// Flips `show_pixel_grid` and reports the new state in the status bar.
    pub(crate) fn toggle_pixel_grid(&mut self);
    /// `true` when `show_pixel_grid` is set and `zoom >= PIXEL_GRID_MIN_ZOOM`.
    pub(crate) fn pixel_grid_visible(&self) -> bool;
}
```

- New field `PaintAppState::show_pixel_grid: bool`, `false` in `with_canvas`.
- `toggle_pixel_grid` sets `status_message` to `"Pixel grid on"` or `"Pixel grid off"`. It does not touch `canvas`, `history`, `texture_dirty`, `selection`, `drag`, or `text_entry`, so an open text entry, shape preview, or floating selection survives the toggle.
- `pixel_grid_visible` uses `>=`, so exactly `4.0` shows the grid and `2.0` (the preset below) does not. `zoom` is always finite (`set_zoom` resets non-finite input), and a NaN comparison would return `false` anyway.
- New `ShortcutCommand::TogglePixelGrid`; `handle_shortcut` dispatches it to `toggle_pixel_grid`. The existing modal guard already drops it while a modal is open.

## Input and Menu (`crates/crust-app/src/app.rs`)

- `handle_shortcuts` maps `Ctrl+G` (`modifiers.command`) to `TogglePixelGrid` in the `ctrl` branch. The branch is skipped while a text field has focus, so `Ctrl+G` typed into the text overlay or a dialog never toggles the grid. Plain `G` still selects `Fill`.
- `ui_view_menu` adds a separator and a checkbox `Pixel Grid (Ctrl+G)` that reflects `show_pixel_grid` and calls `toggle_pixel_grid` when changed.

## Rendering (`crates/crust-app/src/app/pixel_grid.rs`)

```rust
/// Screen positions of the interior pixel boundaries of an axis `len` pixels long,
/// starting at `origin` and scaled by `zoom`, that fall inside `[clip_min, clip_max]`.
fn boundary_positions(len: u32, origin: f32, zoom: f32, clip_min: f32, clip_max: f32)
    -> impl Iterator<Item = f32>;

/// Paints the grid over the canvas image `rect`.
pub(super) fn paint_pixel_grid(painter: &egui::Painter, rect: egui::Rect, zoom: f32, width: u32, height: u32);
```

- Lines sit at boundaries `1..len` (interior only), at `origin + i * zoom`.
- Each line spans only the visible part of the canvas (`painter.clip_rect() ∩ rect`), and only boundaries inside that span are emitted, so a `16384`-pixel canvas at `1600%` emits at most one line per visible screen column of canvas cells.
- The stroke is `1.0 / pixels_per_point` points wide (one physical pixel) and each coordinate goes through `Painter::round_to_pixel_center`, so lines are crisp at any display scale.
- Color `theme::PIXEL_GRID` is `TEXT_SECONDARY` at 50% alpha (premultiplied `#53555c80`), which stays visible on both white and black pixels.
- `ui_viewport` calls `paint_pixel_grid` after the canvas texture and before the viewport border and selection outline, only when `pixel_grid_visible()` returns `true`.

No `unsafe`, `unwrap`, `expect`, panics, or slice indexing in shipping code. The only casts are `u32 -> f32` for canvas indices `<= 16_384`, which are exact in `f32` (`#[expect(clippy::cast_precision_loss, reason = ...)]`).

## Tests

- `state/tests/pixel_grid.rs`: default `false`; toggle flips and sets status; `Ctrl+G` shortcut via `handle_shortcut`; ignored while a modal is open; visibility at `2.0`, just below `4.0`, `4.0`, `8.0`, `16.0`, `MIN_ZOOM`, and after `zoom_in`/`zoom_out` steps; toggling leaves `canvas` bytes, `display_rgba()`, history, and the dirty flag unchanged; a PNG saved with the grid on is byte-identical in pixels to the canvas.
- `app/pixel_grid.rs` unit tests: interior-only boundaries, clipping to a partial view, empty output for a 1-pixel axis or an empty clip, and a headless frame at `400%` with the grid on that emits line shapes while the grid is off or below threshold emits none.
- `app.rs` headless test: `Ctrl+G` toggles the grid through `render_ui`, and is ignored while a modal is open.
- `tests/gui.rs`: `View -> Pixel Grid (Ctrl+G)` toggles the state shown in the status bar, and `Ctrl+G` toggles it back.

## Surface Parity

- gui-only: the overlay exists only in the `crust-app` desktop viewport. `crust-cli`, `openapi/crust-api.yaml`, and `crust-mcp` expose document state and PNG bytes without a rendered viewport, and the grid never changes either.
