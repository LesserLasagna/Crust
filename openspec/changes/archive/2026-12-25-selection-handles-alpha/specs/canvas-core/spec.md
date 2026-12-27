# Delta Specification: Canvas Core

## ADDED Requirements

### Requirement: Selection Buffer Nearest-Neighbor Resizing
`SelectionBuffer` SHALL provide `resize_stretch(new_width, new_height)` using nearest-neighbor integer floor mapping (`src = dst * old / new`), validating `1..=MAX_PNG_DIMENSION` and `MAX_CANVAS_RGBA_BYTES` and returning a cloned buffer when dimensions are unchanged.

#### Scenario: Resize selection buffer with nearest-neighbor resampling
- GIVEN a `SelectionBuffer` with distinct RGBA8 pixels
- WHEN `resize_stretch(new_w, new_h)` is called with valid target dimensions vs `0` or over-budget dimensions
- THEN valid calls return a resized `SelectionBuffer` mapping each `(x, y)` to `(x * old_w / new_w, y * old_h / new_h)` (preserving alpha), while invalid dimensions return `CanvasError`
