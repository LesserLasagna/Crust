# Design: Enforce File Size and RGBA Memory Budget in PNG Loading

## Context

`Canvas::load_png` previously called `std::fs::read(path)` with no size cap and forwarded bytes to `Canvas::from_png_bytes`, which passed `usize::MAX` into `Canvas::from_png_bytes_budgeted`. A crafted `16_384 x 16_384` PNG passes `MAX_PNG_DIMENSION` while requiring `1 GiB` for the decode buffer plus `1 GiB` for RGBA8 normalization.

## Decisions

1. **Co-located default limits in `crust_core::io`**:
   - `pub const MAX_PNG_FILE_BYTES: u64 = 64 * 1024 * 1024;` (`64 MiB`)
   - `pub const MAX_CANVAS_RGBA_BYTES: usize = 64 * 1024 * 1024;` (`64 MiB`, matching `4096 x 4096` RGBA8 and `crust-app`'s existing `clipboard::MAX_CANVAS_RGBA_BYTES` and `settings.rs` startup budget).
   - Using `u64` for `MAX_PNG_FILE_BYTES` avoids `usize`-to-`u64` casts when passing `max_bytes.saturating_add(1)` to `std::io::Read::take` and comparing against `Metadata::len()`.

2. **Two-stage bounded read in `Canvas::load_png`**:
   - Open the file with `File::open(path)?`.
   - Check `meta = file.metadata()?`; if `meta.is_file() && meta.len() > max_bytes`, return `IoError::Io(ErrorKind::InvalidData, ...)` immediately without allocating or reading payload bytes (handles huge regular and sparse files in O(1)).
   - Read through `read_limited(file, max_bytes)`, which wraps the reader in `.take(max_bytes.saturating_add(1))` and rejects `bytes.len() > max_bytes` (guards against TOCTOU file growth and non-regular streams such as FIFOs).

3. **Default RGBA8 budget in `Canvas::from_png_bytes`**:
   - Change `Canvas::from_png_bytes` to delegate to `Self::from_png_bytes_budgeted(bytes, MAX_CANVAS_RGBA_BYTES)` instead of `usize::MAX`.
   - Ensures parity between local disk loads (`load_png`), browser WebAssembly file picker / drag-and-drop (`from_png_bytes`), and CLI/OpenAPI/MCP paths (`load_png`).
   - Preserves `Canvas::from_png_bytes_budgeted` for callers that need an explicit custom budget.

4. **Non-breaking error variant reuse**:
   - Oversized files return `IoError::Io(std::io::Error::new(ErrorKind::InvalidData, ...))`, preserving the exact documented `IoError` variant set and `Error::source()` semantics.
   - Oversized decoded RGBA8 buffers continue returning `IoError::InvalidDimensions(CanvasError::DimensionsOverflow { width, height })` from `from_png_bytes_budgeted`.
   - Existing callers handle these cleanly: `handlers.rs` only special-cases `ErrorKind::NotFound` (404) and maps all other errors to 422 `open_failed`; `persistence.rs` and `crust-cli/src/headless.rs` format `err.to_string()`.
