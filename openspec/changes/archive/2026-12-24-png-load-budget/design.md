# Design: Enforce File Size and RGBA Memory Budget in PNG Loading

## Context

`Canvas::load_png` previously called `std::fs::read(path)` with no size cap and forwarded bytes to `Canvas::from_png_bytes`, which passed `usize::MAX` into `Canvas::from_png_bytes_budgeted`. A crafted `16_384 x 16_384` PNG passes `MAX_PNG_DIMENSION` while requiring `1 GiB` for the decode buffer plus `1 GiB` for RGBA8 normalization.

## Decisions

1. **Single authority for limits in `crust_core::io`**:
   - `pub const MAX_PNG_FILE_BYTES: u64 = 64 * 1024 * 1024;` (`64 MiB`)
   - `pub const MAX_CANVAS_RGBA_BYTES: usize = 64 * 1024 * 1024;` (`64 MiB`, matching `4096 x 4096` RGBA8).
   - Re-exported from `crust_core` and imported by `crust-app` (`clipboard.rs` re-export, `state/settings.rs`, `web_clipboard.rs`) so there is only one definition across the workspace.
   - Using `u64` for `MAX_PNG_FILE_BYTES` avoids `usize`-to-`u64` casts when comparing against `Metadata::len()`.

2. **Shared bounded stream reader (`crust_core::read_limited_bytes`)**:
   - `read_limited_bytes(reader, max_bytes, initial_capacity)` is shared by `read_png_file` and `crust-app/src/clipboard.rs`.
   - Calls `try_reserve_exact(initial_capacity.min(max_bytes))` upfront so regular-file loads preserve the `metadata().len()` size hint.
   - Reads in bounded `8 KiB` stack chunks retrying `ErrorKind::Interrupted`, clamping dynamic growth strictly to `remaining` so capacity never exceeds `max_bytes`, and probes one extra byte on the stack at the exact limit so an EOF check never doubles the vector allocation.
   - Private `read_png_file(path)` binds `MAX_PNG_FILE_BYTES` directly (no test-only limit parameter), rejects oversized regular files via metadata before allocating, and passes `metadata().len()` as `initial_capacity`.

3. **Aligned creation, resize, save, export, and decode budget**:
   - `Canvas::validate_dimensions` (public wrapper over `Canvas::checked_byte_len`) enforces `bytes <= MAX_CANVAS_RGBA_BYTES`, so `Canvas::new`, `Canvas::from_rgba`, `Canvas::resize`, `Canvas::resize_stretch`, `io::checked_rgba_len`, `Canvas::to_png_bytes`, `Canvas::from_png_bytes`, and `Canvas::from_png_bytes_budgeted` all share the exact same hard ceiling.
   - `commit_canvas_resize`, `confirm_resize_canvas`, and `exec_canvas_resize` call `Canvas::validate_dimensions` before committing pending text entries, cancelling strokes, committing floating selections, or clearing selection/dirty/history.
   - Path-based saves and exports (`Canvas::save_png` and `crust-cli` `format_png_output` when `out_path.is_some()`) check `encoded_len <= MAX_PNG_FILE_BYTES` before creating parent directories or opening/truncating destination files. Byte-based browser imports/downloads enforce `MAX_CANVAS_RGBA_BYTES` without the path-only encoded-file cap.

4. **Non-breaking error variant reuse**:
   - Oversized files return `IoError::Io(std::io::Error::new(ErrorKind::InvalidData, ...))`, preserving the exact documented `IoError` variant set and `Error::source()` semantics.
   - `crust-app/src/clipboard.rs` maps `ErrorKind::InvalidData` back to its existing `"clipboard image stream exceeds size limit"` message.
   - Oversized decoded RGBA8 buffers continue returning `IoError::InvalidDimensions(CanvasError::DimensionsOverflow { width, height })`.
   - Existing callers handle these cleanly: `handlers.rs` only special-cases `ErrorKind::NotFound` (404) and maps all other errors to 422 `open_failed`; `persistence.rs` and `crust-cli/src/headless.rs` format `err.to_string()`.
