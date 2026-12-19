# Design: Interactive Canvas Resize Handles and Crop/Stretch Options

## Core API (`crates/crust-core/src/canvas.rs` and `lib.rs`)

```rust
/// Algorithm used when resizing a [`Canvas`] to different dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ResizeMode {
    /// Preserve overlapping top-left pixels and fill exposed area with `fill`.
    #[default]
    Crop,
    /// Resample the full image to target dimensions with nearest-neighbor sampling.
    Stretch,
}

impl Canvas {
    /// Resizes the canvas using nearest-neighbor sampling. No-op (leaves `dirty`
    /// unchanged) if dimensions are identical.
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`] or [`CanvasError::DimensionsOverflow`]
    /// if the new dimensions are invalid.
    pub fn resize_stretch(&mut self, new_width: u32, new_height: u32) -> Result<(), CanvasError>;
}
```

- Exact nearest-neighbor mapping (matching existing `api/handlers.rs` and `crust-cli/src/headless.rs`):
  - `src_x = (u64::from(x) * u64::from(old_w)) / u64::from(new_w)`
  - `src_y = (u64::from(y) * u64::from(old_h)) / u64::from(new_h)`
- Uses `Canvas::checked_byte_len` and checked/saturating slice access with zero `unsafe`, `unwrap`, `expect`, panics, or unchecked indexing.
- Returns `Ok(())` without changing `dirty` when `new_width == self.width && new_height == self.height`.
- Sets `self.dirty = true` on dimension change.
- `crates/crust-app/src/api/handlers.rs` replaces `stretch_canvas` and `crates/crust-cli/src/headless.rs` replaces `scale_nearest_neighbor` with calls to `Canvas::resize_stretch`, eliminating duplication (`cargo xtask check`).

## Application State (`crates/crust-app/src/state/resize.rs`)

New module to keep `crates/crust-app/src/state.rs` (currently 1317 lines) well under the 1500-line limit:

```rust
/// Interactive canvas edge/corner resize handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResizeHandle {
    /// Right edge handle (adjusts width only).
    Right,
    /// Bottom edge handle (adjusts height only).
    Bottom,
    /// Bottom-right corner handle (adjusts width and height).
    BottomRight,
}

/// Active interactive canvas resize drag preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CanvasResizeDrag {
    /// Handle being dragged.
    pub(crate) handle: ResizeHandle,
    /// Live preview width in canvas pixels (`1..=MAX_PNG_DIMENSION`).
    pub(crate) preview_width: u32,
    /// Live preview height in canvas pixels (`1..=MAX_PNG_DIMENSION`).
    pub(crate) preview_height: u32,
}
```

- New field `PaintAppState::resize_drag: Option<CanvasResizeDrag>`, initialized to `None`.
- `begin_canvas_resize(&mut self, handle: ResizeHandle)`:
  - Ignored when `self.modal != ActiveModal::None`.
  - Sets `self.resize_drag = Some(CanvasResizeDrag { handle, preview_width: self.canvas.width(), preview_height: self.canvas.height() })`.
  - Does not mutate `canvas`, `history`, `is_dirty()`, or `texture_dirty`.
- `update_canvas_resize(&mut self, canvas_x: f32, canvas_y: f32)`:
  - Clamps finite rounded coordinates to `1..=MAX_PNG_DIMENSION` (`1..=16_384`); non-finite values keep the current preview dimension on that axis.
  - `Right` updates only `preview_width`; `Bottom` updates only `preview_height`; `BottomRight` updates both.
  - Leaves `canvas`, `history`, `is_dirty()`, and `texture_dirty` untouched.
- `commit_canvas_resize(&mut self)`:
  - Takes `self.resize_drag`. If `(preview_width, preview_height) == (self.canvas.width(), self.canvas.height())`, returns immediately as a no-op (leaving `canvas`, `history`, `dirty`, `selection`, and `text_entry` untouched).
  - Otherwise calls `confirm_text_entry()`, `cancel_stroke()`, `commit_floating_selection()`, clears `self.selection`, clones `before = self.canvas.clone()`, calls `self.canvas.resize(preview_width, preview_height, self.secondary_color)`, pushes `&before` onto `self.history`, sets `self.texture_dirty = true`, and updates `status_message` to `"Resized canvas to {pw}x{ph}"`.
  - On `CanvasError`, leaves `self.canvas` and `self.history` unchanged and records the error in `status_message`.
- `cancel_canvas_resize(&mut self)`:
  - Clears `self.resize_drag` without mutating `canvas`, `history`, or `dirty`.
  - `cancel_selection_or_drag()` checks `self.resize_drag.is_some()` first so `Escape` cancels an active handle drag cleanly without disturbing an underlying selection.
- `status_bar_summary()` (`state/formatting.rs`):
  - When `self.resize_drag` is `Some(drag)`, formats the dimension segment as `"{w}x{h} → {pw}x{ph}"` instead of `"{w}x{h}"`.

### Modal State (`ActiveModal::ResizeCanvas`)

Add fields to `ActiveModal::ResizeCanvas`:
- `mode: ResizeMode` (default `ResizeMode::Crop`)
- `lock_aspect: bool` (default `false`)
- `aspect_ratio: f64` (initialized to `f64::from(w) / f64::from(h)` when opening the modal)

Helpers on `PaintAppState`:
- `set_resize_lock_aspect(&mut self, locked: bool)`: when transitioning `false -> true`, refreshes `aspect_ratio` from current valid parsed `(width, height)` if both parse as positive integers in `1..=MAX_PNG_DIMENSION` (otherwise keeps existing `aspect_ratio`).
- `sync_resize_width(&mut self)` / `sync_resize_height(&mut self)`: when `lock_aspect` is `true` and the edited field parses as a valid positive integer, updates the paired field to the rounded aspect-preserving integer clamped to `1..=MAX_PNG_DIMENSION`; leaves the paired field untouched when input is empty or invalid.
- `confirm_resize_canvas()`:
  - Parses `width_text` and `height_text` as integers in `1..=MAX_PNG_DIMENSION`, showing inline errors on `0`, non-integer, or `> 16_384`.
  - If `(new_w, new_h) == (self.canvas.width(), self.canvas.height())`, closes modal as a no-op regardless of `mode`.
  - Otherwise runs `confirm_text_entry()`, `cancel_stroke()`, `commit_floating_selection()`, clears `selection`, clones `before`, applies `ResizeMode::Crop => self.canvas.resize(new_w, new_h, self.secondary_color)` or `ResizeMode::Stretch => self.canvas.resize_stretch(new_w, new_h)`, pushes `&before` onto `self.history` once, marks `texture_dirty = true`, closes the modal, and sets `status_message = "Resized canvas to {new_w}x{new_h}"`.

## Viewport Handles and Modal UI (`crates/crust-app/src/app/resize_handles.rs` and `app.rs`)

- Constants:
  - `RESIZE_HANDLE_SIZE = 7.0` logical pixels (drawn square).
  - `RESIZE_HANDLE_HIT_SIZE = 11.0` logical pixels (interactive hitbox).
  - `SCROLL_HANDLE_MARGIN = RESIZE_HANDLE_HIT_SIZE + 4.0` reserved on the right and bottom of the `ScrollArea` so handles remain visible and draggable without clipping.
- Placement relative to canvas `rect`:
  - `Right`: centered vertically at `(rect.right() + RESIZE_HANDLE_SIZE * 0.5, rect.center().y)`.
  - `Bottom`: centered horizontally at `(rect.center().x, rect.bottom() + RESIZE_HANDLE_SIZE * 0.5)`.
  - `BottomRight`: at `(rect.right() + RESIZE_HANDLE_SIZE * 0.5, rect.bottom() + RESIZE_HANDLE_SIZE * 0.5)`.
- Interaction:
  - Disabled/inert while `self.state.modal != ActiveModal::None`.
  - Cursors on hover or drag: `ResizeHorizontal` (`Right`), `ResizeVertical` (`Bottom`), `ResizeNwSe` (`BottomRight`).
  - Handle press/drag calls `begin_canvas_resize(handle)` on `drag_started_by(Primary)`, `update_canvas_resize((pos.x - rect.min.x) / zoom, (pos.y - rect.min.y) / zoom)` while dragging, and `commit_canvas_resize()` on `drag_stopped()`.
- Visuals (Forge over Nocturne, zero shadows):
  - Resting handle: `theme::PANEL` fill, `1px` `theme::BORDER_VIOLET` stroke.
  - Hovered or active drag handle: `theme::ACCENT_CORAL` fill and stroke.
  - Preview outline during active drag: dashed `1px` `theme::SPARK` rectangle from `rect.min` with size `(preview_width * zoom, preview_height * zoom)`, painted on the unclipped scroll-area painter so expansions show past the current canvas edge.
- Menus:
  - `Image` menu adds a separator and `Resize Canvas...` calling `self.state.open_resize_modal()`.
  - `Edit -> Resize...` stays wired to `self.state.open_resize_modal()`.
- Modal body:
  - `Width:` and `Height:` inputs (triggering `sync_resize_width()` / `sync_resize_height()` when `response.changed()`).
  - `Lock aspect ratio` checkbox.
  - Radio buttons: `Crop / Extend` (`ResizeMode::Crop`) and `Stretch (nearest-neighbor)` (`ResizeMode::Stretch`).
  - Inline error label (`theme::STATUS_ERROR`).

## Cross-Spec Impact

- `canvas-core` adds `ResizeMode` and `Canvas::resize_stretch`; existing `Canvas::resize` stays identical.
- `paint-ui` extends `ActiveModal::ResizeCanvas` and adds non-mutating drag handles without breaking zoom, pixel grid, shortcuts, or theme invariants.
- `crust-api`, `crust-cli`, and `crust-mcp` remain contract-compatible; `api/handlers.rs` and `cli/headless.rs` share `Canvas::resize_stretch`.

## Surface Parity

- Desktop GUI (`crust-app`): interactive edge/corner handles, dashed preview outline, status-bar live preview, `Image -> Resize Canvas...` modal with `Crop / Extend` vs `Stretch (nearest-neighbor)` and aspect-ratio lock, and single-step undo.
- WebAssembly (`wasm32`): compiles and executes the identical `PaintAppState` and `resize_handles.rs` paths in `eframe::WebRunner` with zero native-only APIs.
- CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`): existing `POST /v1/canvas/resize`, `crust-cli canvas resize`, and `crust-mcp` `canvas_resize` share exact nearest-neighbor semantics via `crust_core::Canvas::resize_stretch`.
- `gui-only:` drag handles, dashed preview outline, hover cursors, and the modal aspect-ratio lock toggle are interactive viewport/dialog features.

## Verification Strategy

- `crust-core` unit tests: `Canvas::resize_stretch` upscale/downscale exact pixel mapping, `1x1` edge case, same-size clean no-op, zero/overflow errors, and `dirty` tracking.
- `crust-app` state tests (`state/tests/resize.rs`): handle begin/update/commit/cancel (`Right`, `Bottom`, `BottomRight`), clamping to `[1, 16_384]`, non-finite input safety, no-op release, single undo/redo snapshot, `Escape` cancel preserving selection, `status_bar_summary()` preview formatting, modal `Crop` vs `Stretch` commit, aspect-ratio lock sync in both directions, invalid/overflow inline errors, and modal no-op.
- `crust-app` UI tests (`app/resize_handles.rs` and `app/tests.rs`): handle hitbox placement, cursor mapping, dashed preview shapes while dragging, `Image -> Resize Canvas...` menu entry, modal radio/checkbox rendering, and modal inertness when open.
- Gate & parity checks: `scripts/build-wasm`, `scripts/test-deploy-web`, and `scripts/in-container just gate`.
