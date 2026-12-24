# Design: Flood-Fill Seed Bounds and GPU Texture Upload Guard

## Flood-Fill Seed Queue (`crates/crust-core/src/tools.rs`)

- Introduce `const MAX_FLOOD_FILL_STACK: usize = 16_384;` (128 KiB for `(i32, i32)` entries).
- Replace the raw `Vec<(i32, i32)>` with a private `SeedQueue` holding:
  - `stack: Vec<(i32, i32)>` — capped at `MAX_FLOOD_FILL_STACK` entries.
  - `pending: Option<SeedBitset>` — lazily allocated 1-bit-per-pixel bitset (`ceil(w * h / 8)` bytes, at most 1/32 of the canvas RGBA buffer) created only when a push arrives while `stack.len() == MAX_FLOOD_FILL_STACK`.
- Fast path: normal fills never hit `MAX_FLOOD_FILL_STACK` and incur zero extra allocation.
- Overflow path: once `pending` is allocated, subsequent seeds are inserted idempotently into `pending` (deduplicating repeated neighbor pushes in `O(1)`). Whenever `stack` empties, `pending.drain_into` scans from a rotating word cursor (`trailing_zeros()`), clearing bits and pushing up to `MAX_FLOOD_FILL_STACK` pixels that still match `target`.
- Exactness and termination: because `pending` only queues coordinates observed to match `target` during span scanning, it never leaks across pre-existing `replacement` pixels. Every drained bit is cleared before re-checking, and any pixel actually filled turns from `target` to `replacement`, strictly decreasing remaining `target` pixels.

## Texture Upload Guard (`crates/crust-app/src/app.rs`)

- Add `fn texture_upload_error(width: u32, height: u32, max_texture_side: usize) -> Option<String>` validating:
  - `width > 0 && height > 0`
  - `limit = usize::try_from(crust_core::MAX_PNG_DIMENSION).unwrap_or(16_384).min(max_texture_side)` is non-zero
  - `width <= limit && height <= limit`
- Add `texture_error: Option<String>` to `PaintApp` (default `None`).
- In `PaintApp::sync_texture`:
  - Re-check whenever `self.state.texture_dirty || self.texture.is_none()`.
  - Before calling `self.state.display_rgba()`, validate dimensions via `texture_upload_error`.
  - After obtaining `rgba`, verify `expected_bytes == Some(rgba.len())` before calling `egui::ColorImage::from_rgba_unmultiplied`.
  - On error: drop any stale `self.texture`, clear `self.state.texture_dirty`, and (only when the error string changes) emit `tracing::warn!`, update `self.state.status_message`, and store `self.texture_error = Some(err)`.
  - On success: clear `self.texture_error = None`.
- In `PaintApp::ui_viewport`: when `self.texture.is_none()` and `self.texture_error` is `Some(msg)`, render the message cleanly inside the viewport using `theme::STATUS_ERROR`.
