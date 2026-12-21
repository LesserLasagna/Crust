# Specification: PNG I/O

## Purpose

Defines pure-Rust PNG encoding, decoding, dimension safety guards, pixel format normalization, and structured error reporting in `crust-core`.

## Surface Parity

- Desktop/Web GUI: `crust-app` uses `Canvas::from_png_bytes` and `Canvas::to_png_bytes` across both native desktop and browser WebAssembly (`wasm32`) so dimension bounds (`MAX_PNG_DIMENSION`), RGBA8 normalization, and error semantics are identical regardless of whether bytes come from local disk, browser file pickers, Blob downloads, or canvas drag-and-drop. For OS/browser clipboard PNG payloads on both targets, `crust-app` additionally shares `decode_bounded_clipboard_png` (`Canvas::from_png_bytes_budgeted`) and `encode_clipboard_png` with stricter clipboard limits (`MAX_CLIPBOARD_DIM` `16_384`, `MAX_CLIPBOARD_PNG_BYTES` `32 MiB`, `MAX_CANVAS_RGBA_BYTES` `64 MiB`) without changing ordinary file I/O decoding semantics.
- CLI/OpenAPI/MCP: `crust-cli`, `openapi/crust-api.yaml`, and `crust-mcp` operate on local filesystem paths using the same `crust-core` `load_png` / `save_png` guarantees without browser picker dependencies.

## Requirements

### Requirement: Memory-First PNG Encoding
`Canvas` SHALL encode its RGBA8 buffer into standard 8-bit RGBA PNG bytes via `to_png_bytes` and write files via `save_png` without altering `is_dirty()` or truncating an existing file on encode error.

#### Scenario: Encode and save PNG round-trip
- GIVEN a canvas containing multi-color and transparent pixels
- WHEN `to_png_bytes()` or `save_png(path)` succeeds
- THEN decoding the produced PNG restores identical dimensions and RGBA bytes while `save_png` leaves `is_dirty()` unchanged

#### Scenario: Save failure on invalid path surfaces IoError
- GIVEN a non-existent parent directory path
- WHEN `save_png(path)` is called
- THEN it returns `Err(IoError::Io(_))`

### Requirement: Pre-Allocation Dimension Guard on PNG Decode
`Canvas::from_png_bytes` SHALL validate PNG header dimensions before allocating frame buffers, rejecting zero dimensions, arithmetic overflows, and widths or heights exceeding `MAX_PNG_DIMENSION` (`16_384`).

#### Scenario: Reject oversized PNG header before frame allocation
- GIVEN PNG bytes whose IHDR specifies a width or height greater than `MAX_PNG_DIMENSION`
- WHEN `Canvas::from_png_bytes` decodes the header
- THEN it returns `Err(IoError::InvalidDimensions(_))` without allocating a full pixel buffer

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
