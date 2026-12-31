# Specification: PNG I/O

## Purpose

Defines pure-Rust PNG encoding, decoding, dimension safety guards, pixel format normalization, and structured error reporting in `crust-core`.

## Surface Parity

- Desktop/Web GUI: path-based native desktop Open/Save (`confirm_open_path` via `Canvas::load_png` and `Canvas::save_png`) enforces both `MAX_PNG_FILE_BYTES` (`64 MiB` encoded-file cap) and `MAX_CANVAS_RGBA_BYTES` (`64 MiB` decoded RGBA8 budget), rejecting oversized outputs before opening or truncating destination paths. Byte-based browser WebAssembly (`wasm32`) imports and downloads (`open_png_bytes` via `Canvas::from_png_bytes` and `Canvas::to_png_bytes` Blob downloads) enforce `MAX_CANVAS_RGBA_BYTES` (`64 MiB`) and `MAX_PNG_DIMENSION` (`16_384`) without a path-only `MAX_PNG_FILE_BYTES` encoded-file cap. For OS/browser clipboard PNG payloads on both targets, `crust-app` additionally shares `decode_bounded_clipboard_png` (`Canvas::from_png_bytes_budgeted`), `encode_clipboard_png`, and `crust_core::read_limited_bytes` with stricter encoded-stream limits (`MAX_CLIPBOARD_DIM` `16_384`, `MAX_CLIPBOARD_PNG_BYTES` `32 MiB`, `MAX_CANVAS_RGBA_BYTES` `64 MiB`).
- CLI/OpenAPI/MCP: `crust-cli`, `openapi/crust-api.yaml`, and `crust-mcp` operate on local filesystem paths using the same `crust-core` `load_png` / `save_png` guarantees and `format_png_output` pre-write `MAX_PNG_FILE_BYTES` guard (`--out`), rejecting oversized exports before creating parent directories or overwriting destinations.

## Requirements

### Requirement: Memory-First PNG Encoding
`Canvas` SHALL encode its RGBA8 buffer into standard 8-bit RGBA PNG bytes via `to_png_bytes` and write files via `save_png` without altering `is_dirty()` or truncating an existing file on encode error. Because every constructed `Canvas` enforces `MAX_PNG_DIMENSION` and `MAX_CANVAS_RGBA_BYTES`, PNG encode and decode dimension limits are symmetric and any constructed canvas round-trips back through `from_png_bytes`.

#### Scenario: Encode and save PNG round-trip
- GIVEN a canvas containing multi-color and transparent pixels (including boundary dimensions such as `16384x1024`)
- WHEN `to_png_bytes()` or `save_png(path)` succeeds
- THEN decoding the produced PNG via `from_png_bytes` or `load_png` restores identical dimensions and RGBA bytes while `save_png` leaves `is_dirty()` unchanged

#### Scenario: Save failure on invalid path surfaces IoError
- GIVEN a non-existent parent directory path
- WHEN `save_png(path)` is called
- THEN it returns `Err(IoError::Io(_))`

### Requirement: Pre-Allocation Dimension Guard on PNG Decode
`Canvas::from_png_bytes` and `Canvas::load_png` SHALL validate PNG header dimensions before allocating frame buffers, rejecting zero dimensions, arithmetic overflows, widths or heights exceeding `MAX_PNG_DIMENSION` (`16_384`), and decoded RGBA8 buffers exceeding `MAX_CANVAS_RGBA_BYTES` (`64 MiB`).

#### Scenario: Reject oversized PNG header before frame allocation
- GIVEN PNG bytes whose IHDR specifies a width or height greater than `MAX_PNG_DIMENSION`
- WHEN `Canvas::from_png_bytes` decodes the header
- THEN it returns `Err(IoError::InvalidDimensions(_))` without allocating a full pixel buffer

#### Scenario: Reject PNG dimensions exceeding RGBA memory budget
- GIVEN PNG bytes whose IHDR dimensions are at most `MAX_PNG_DIMENSION` per side but produce more than `MAX_CANVAS_RGBA_BYTES` (`64 MiB`) of RGBA8 data (such as `4097x4096`)
- WHEN `Canvas::from_png_bytes` or `Canvas::load_png` decodes the header
- THEN it returns `Err(IoError::InvalidDimensions(CanvasError::DimensionsOverflow { .. }))` without allocating a frame buffer

### Requirement: Bounded File Read on PNG Load
`Canvas::load_png` SHALL enforce `MAX_PNG_FILE_BYTES` (`64 MiB`) via `read_limited_bytes` (shared with `crust-app` clipboard reads), rejecting oversized regular files via metadata, reserving the regular-file metadata size hint, and probing EOF on a stack sentinel so capacity never doubles past the limit; `Canvas::save_png` SHALL reject encoded outputs exceeding `MAX_PNG_FILE_BYTES` before opening or truncating `path`.

#### Scenario: Reject oversized PNG file before full read
- GIVEN a PNG file on disk larger than `MAX_PNG_FILE_BYTES` (`64 MiB`) or a stream exceeding the byte cap
- WHEN `Canvas::load_png(path)` or `read_limited_bytes` reads the input
- THEN it returns `Err(IoError::Io(_))` / `Err(ErrorKind::InvalidData)` without reading past `limit + 1` or doubling buffer capacity at the exact limit

#### Scenario: Load valid PNG file within budgets
- GIVEN a valid PNG file within `MAX_PNG_FILE_BYTES` and `MAX_CANVAS_RGBA_BYTES`
- WHEN `Canvas::load_png(path)` is called
- THEN it returns `Ok(canvas)` with normalized RGBA8 pixels and `is_dirty() == false`

### Requirement: PNG Pixel Format Normalization
`Canvas::from_png_bytes` and `Canvas::load_png` SHALL expand and strip supported PNG color formats (RGBA, RGB, Grayscale, Grayscale+Alpha, Indexed with optional `tRNS`, and 16-bit depth) into tightly packed RGBA8 `Canvas` values with `is_dirty() == false`.

#### Scenario: Normalize non-RGBA PNG color types
- GIVEN valid PNG bytes encoded as 8-bit RGB, Grayscale, Grayscale+Alpha, Indexed+`tRNS`, or 16-bit RGBA
- WHEN `Canvas::from_png_bytes` decodes the image
- THEN it returns an RGBA8 `Canvas` with expected opaque or expanded alpha channels and `is_dirty() == false`

### Requirement: Structured PNG Error Reporting
`IoError` SHALL expose `Io`, `Decode`, `Encode`, `InvalidDimensions`, `UnsupportedFormat`, and `InvalidBufferSize` variants implementing `Display`, `Error::source`, and conversions from `std::io::Error` and `CanvasError`.

#### Scenario: Reject empty or corrupt PNG input
- GIVEN an empty byte slice, non-PNG bytes, or a truncated PNG stream
- WHEN `Canvas::from_png_bytes` is called
- THEN it returns `Err(IoError::Decode(_))`

#### Scenario: Load missing PNG file
- GIVEN a path that does not exist on disk
- WHEN `Canvas::load_png(path)` is called
- THEN it returns `Err(IoError::Io(_))` with a non-empty `Display` message and underlying `Error::source()`
