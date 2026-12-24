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
`Canvas::load_png` SHALL enforce `MAX_PNG_FILE_BYTES` (`64 MiB`) before and during reads by rejecting oversized regular files via metadata and capping reads with `Read::take(limit + 1)` instead of an unbounded `std::fs::read`.

#### Scenario: Reject oversized PNG file before full read
- GIVEN a PNG file on disk larger than `MAX_PNG_FILE_BYTES` (`64 MiB`) or a stream exceeding the byte cap
- WHEN `Canvas::load_png(path)` reads the input
- THEN it returns `Err(IoError::Io(_))` with `ErrorKind::InvalidData` and a descriptive message without reading past the cap

#### Scenario: Load valid PNG file within budgets
- GIVEN a valid PNG file within `MAX_PNG_FILE_BYTES` and `MAX_CANVAS_RGBA_BYTES`
- WHEN `Canvas::load_png(path)` is called
- THEN it returns `Ok(canvas)` with normalized RGBA8 pixels and `is_dirty() == false`
