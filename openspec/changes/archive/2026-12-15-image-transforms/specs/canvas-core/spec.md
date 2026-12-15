# Delta Specification: Canvas Core

## ADDED Requirements

### Requirement: Pure-Rust Image Transformations on Canvas and Selection Buffers
`crust-core` SHALL provide `ImageTransform` (`Rotate90Cw`, `Rotate90Ccw`, `Rotate180`, `FlipHorizontal`, `FlipVertical`, `InvertColors`) via `Canvas::apply_transform` (with explicit convenience methods) and `SelectionBuffer::apply_transform`, preserving alpha on color inversion, updating dimensions on 90-degree rotations, handling odd/even rectangular and `1x1` dimensions, and marking mutated canvases dirty.

#### Scenario: 90-degree rotations swap dimensions and rotate pixel coordinates
- GIVEN a rectangular canvas of odd/even dimensions (such as `3x2`) with distinct corner pixels and a `1x1` edge-case canvas
- WHEN `rotate_90_cw()`, `rotate_90_ccw()`, or `rotate_180()` runs
- THEN 90-degree rotations produce dimensions `(height, width)`, applying CW then CCW (or four CW rotations) restores original pixels and dimensions, `1x1` dimensions stay `(1, 1)`, and `is_dirty()` becomes `true`

#### Scenario: Flips mirror along axes and invert preserves alpha
- GIVEN a `Canvas` or `SelectionBuffer` with RGBA pixels including non-255 alpha values
- WHEN `flip_horizontal()`, `flip_vertical()`, and `invert_colors()` run
- THEN flips mirror row/column pixels accurately (`flip` twice is identity) and `invert_colors()` transforms `(r, g, b, a)` to `(255 - r, 255 - g, 255 - b, a)`
