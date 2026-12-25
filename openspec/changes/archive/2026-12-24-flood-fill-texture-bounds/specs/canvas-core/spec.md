# Delta Specification: Canvas Core

## MODIFIED Requirements

### Requirement: Iterative Flood Fill and Color Picking
`Canvas` SHALL provide an iterative scanline `flood_fill` with a bounded seed stack and deduplicated overflow tracking that avoids unbounded stack growth, preserves exact connected-component filling without leaking across pre-existing replacement pixels, and returns `false` without dirtying when `origin` is out of bounds or already equals the replacement color, alongside `pick_color`.

#### Scenario: Flood fill stops at enclosing boundary
- GIVEN an enclosed region on a canvas
- WHEN `flood_fill(origin, replacement)` runs inside the region
- THEN only the connected component matching the origin color changes to `replacement` and `is_dirty()` becomes `true`

#### Scenario: Pathological pattern stays bounded and exact
- GIVEN a canvas with a dense comb, checkerboard, or spiral pattern exceeding the live seed-stack cap alongside a disconnected target region separated by pre-existing `replacement` pixels
- WHEN `flood_fill(origin, replacement)` runs
- THEN the live seed stack stays bounded, overflow seeds are deduplicated, every connected `target` pixel is filled, pre-existing `replacement` pixels act as traversal barriers, and disconnected `target` regions remain untouched

#### Scenario: Same-color flood fill is a clean no-op
- GIVEN a clean canvas where `origin` already has `replacement` color
- WHEN `flood_fill(origin, replacement)` is called
- THEN it returns `false` and `is_dirty()` stays `false`

#### Scenario: Eyedropper color picking
- GIVEN a canvas with known pixel colors
- WHEN `pick_color(point)` is called inside or outside bounds
- THEN it returns `Some(color)` in bounds and `None` out of bounds
