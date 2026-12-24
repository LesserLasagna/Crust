# Delta Specification: PNG I/O

## MODIFIED Requirements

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

## ADDED Requirements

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
