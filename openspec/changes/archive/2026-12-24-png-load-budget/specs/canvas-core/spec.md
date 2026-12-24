# Delta Specification: Canvas Core

## MODIFIED Requirements

### Requirement: Canvas Dimension Validation and Buffer Invariants
`Canvas` SHALL store a tightly packed RGBA8 buffer of `width * height * 4` bytes within `MAX_CANVAS_RGBA_BYTES` (`64 MiB`), rejecting zero dimensions, arithmetic overflows, over-budget sizes, and mismatched buffer lengths without modifying dirty state on construction or resize.

#### Scenario: Reject zero, overflowing, or over-budget dimensions
- GIVEN a width or height of `0` or dimensions whose `width * height * 4` overflows `u32`/`usize` or exceeds `MAX_CANVAS_RGBA_BYTES` (such as `4097x4096`)
- WHEN `Canvas::new`, `Canvas::from_rgba`, `Canvas::resize`, or `Canvas::resize_stretch` is called
- THEN it returns `CanvasError::ZeroDimension` or `CanvasError::DimensionsOverflow` without mutating existing state or saved files

#### Scenario: Construct canvas from validated RGBA buffer
- GIVEN valid dimensions `(width, height)` and a byte vector
- WHEN `Canvas::from_rgba` is called with exact length `width * height * 4`
- THEN construction succeeds with `is_dirty() == false`, whereas any other length returns `CanvasError::BufferLengthMismatch`
