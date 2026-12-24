# Design: Flood-Fill Seed Bounds and GPU Texture Upload Guard

## Flood-Fill Seed Queue (`crates/crust-core/src/tools.rs`)

- Introduce `const MAX_FLOOD_FILL_STACK: usize = 16_384;` (128 KiB for `(i32, i32)` entries).
- Replace the raw `Vec<(i32, i32)>` with a private `SeedQueue` holding:
  - `stack: Vec<(i32, i32)>` — capped at `MAX_FLOOD_FILL_STACK` entries.
  - `pending: Option<SeedBitset>` — lazily allocated only when a push arrives while `stack.len() == MAX_FLOOD_FILL_STACK`. It allocates `8 * ceil(w * h / 64)` bytes for `bits: Vec<u64>` (1 bit per pixel, rounded up to 64-bit words) plus `active_words: Vec<usize>` (at most one entry per bitmap word, i.e., `<= ceil(w * h / 64) * size_of::<usize>()` bytes plus vector spare capacity). On a 64-bit host, worst-case overflow overhead is up to `~2 * ceil(w * h / 8)` bytes (two 8-byte entries per 64-pixel word, ~1/16 of an RGBA8 buffer, not the raw 1/32 bitmap ratio alone).
- Fast path: normal fills never hit `MAX_FLOOD_FILL_STACK` and incur zero extra allocation.
- Overflow path: pushes continue using the live `stack` whenever `stack.len() < MAX_FLOOD_FILL_STACK` so sparse continuations never pay bitmap overhead. Only pushes arriving when `stack.len() == MAX_FLOOD_FILL_STACK` spill into `pending`, which deduplicates repeated neighbor pushes in `O(1)` and tracks nonempty bitmap words in `active_words` (unique indices for words transitioning `0 -> nonzero`). Whenever `stack` empties, `pending.drain_into` pops nonempty words directly from `active_words`, clearing bits (`trailing_zeros()`) and refilling up to `MAX_FLOOD_FILL_STACK` pixels that still match `target` — avoiding linear scans of empty bitmap ranges.
- Exactness and termination: because `pending` only queues coordinates observed to match `target` during span scanning, pre-existing `replacement` pixels act as traversal barriers and disconnected target regions remain untouched. Every drained bit is cleared before re-checking, and any pixel actually filled turns from `target` to `replacement`, strictly decreasing remaining `target` pixels.

## Texture Upload Guard (`crates/crust-app/src/app.rs`)

- Add `fn validate_texture_dimensions(width: u32, height: u32, max_texture_side: usize) -> Result<(usize, usize), String>` validating:
  - `width > 0 && height > 0`
  - `limit = usize::try_from(crust_core::MAX_PNG_DIMENSION).unwrap_or(16_384).min(max_texture_side)` is non-zero
  - `width` and `height` convert cleanly to `usize` and satisfy `width <= limit && height <= limit`
- Add `texture_error: Option<String>` to `PaintApp` (default `None`).
- In `PaintApp::sync_texture`:
  - Re-check whenever `self.state.texture_dirty || self.texture.is_none()`.
  - Before calling `self.state.display_rgba()`, validate and convert dimensions via `validate_texture_dimensions`.
  - After obtaining `rgba`, verify `expected_bytes == Some(rgba.len())` before calling `egui::ColorImage::from_rgba_unmultiplied`.
  - On error: drop any stale `self.texture`, clear `self.state.texture_dirty`, and (only when the error string changes) emit `tracing::warn!`, update `self.state.status_message`, and store `self.texture_error = Some(err)`.
  - On success: clear `self.texture_error = None`.
- In `PaintApp::ui_viewport`: capture `viewport_rect = ui.max_rect()` outside `ScrollArea`, and when `self.texture.is_none()` and `self.texture_error` is `Some(msg)`, render the wrapped message with a subtle panel frame centered in `viewport_rect` using `theme::STATUS_ERROR` so narrow canvases never clip it.
