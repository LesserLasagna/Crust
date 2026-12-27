# Delta Specification: Canvas Core

## ADDED Requirements

### Requirement: Alpha-Composited Image Placement and Preview
`Canvas` SHALL provide `composite_region` and `copy_rgba_with_composite_preview` to composite a `SelectionBuffer` at a target `Point` using Porter-Duff `source-over` alpha blending with bounds clipping, preserving underlying pixels where source alpha is `0`, blending semi-transparent pixels accurately, marking `dirty` on `composite_region` when in-bounds pixels are written, and leaving `self` and `self.is_dirty()` untouched during `copy_rgba_with_composite_preview`.

#### Scenario: Composite transparent and semi-transparent patch over canvas
- GIVEN a canvas with opaque painted pixels and a `SelectionBuffer` containing fully transparent (`alpha = 0`), semi-transparent (`0 < alpha < 255`), and opaque (`alpha = 255`) pixels
- WHEN `composite_region(offset, &patch)` runs
- THEN transparent patch pixels leave the underlying canvas pixels unchanged, opaque patch pixels replace them, semi-transparent pixels blend via Porter-Duff `source-over`, and `is_dirty()` becomes `true`

#### Scenario: Composite preview is non-mutating and clips out-of-bounds offsets
- GIVEN a clean canvas and a `SelectionBuffer` at a negative or partially out-of-bounds `Point`
- WHEN `copy_rgba_with_composite_preview(&mut out, offset, &patch)` runs
- THEN `out` contains the clipped Porter-Duff `source-over` preview while `self.as_rgba()` and `self.is_dirty()` remain unchanged
