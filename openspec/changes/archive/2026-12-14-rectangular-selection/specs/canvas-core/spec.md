# Delta Specification: Canvas Core — Rectangular Selection

## ADDED Requirements

### Requirement: Selection Geometry and Detached Pixel Buffer
`crust-core` SHALL provide a non-empty `SelectionRect` normalized and clamped to canvas bounds along with a `SelectionBuffer` holding a tightly packed RGBA8 pixel patch.

#### Scenario: Normalize and clamp reverse drag bounds
- GIVEN a `100x80` canvas and drag endpoints `(40, 50)` to `(10, 20)`
- WHEN `SelectionRect::from_points_clamped(start, end, 100, 80)` is called
- THEN it returns `Some(SelectionRect { x: 10, y: 20, width: 31, height: 31 })`

#### Scenario: Reject selection completely outside canvas
- GIVEN a `100x80` canvas and drag endpoints `(-20, -20)` to `(-1, -1)`
- WHEN `SelectionRect::from_points_clamped` is called
- THEN it returns `None`

### Requirement: Copy, Clear, Blit, and Crop Canvas Regions
`Canvas` SHALL provide `copy_region`, `clear_region`, `blit_region` (supporting negative or partially out-of-bounds offsets with safe clipping), and `crop` (shrinking or resizing to a `SelectionRect` while preserving pixels and marking `dirty`).

#### Scenario: Copy and clear a rectangular region
- GIVEN a canvas containing painted pixels inside a `SelectionRect`
- WHEN `copy_region(rect)` and `clear_region(rect, bg)` are executed
- THEN the returned `SelectionBuffer` preserves the original pixels and the canvas region is filled with `bg` and marked dirty

#### Scenario: Blit floating selection across canvas boundaries
- GIVEN a `SelectionBuffer` placed at an offset partially outside the canvas
- WHEN `blit_region(offset, &patch)` runs
- THEN only in-bounds pixels are written without panicking or out-of-bounds indexing and `is_dirty()` becomes `true`

#### Scenario: Crop canvas to selection bounds
- GIVEN a canvas with distinct pixels inside `rect`
- WHEN `Canvas::crop(rect)` is called
- THEN canvas dimensions equal `(rect.width, rect.height)`, pixels match the selected sub-region, and `is_dirty()` becomes `true`

### Requirement: Non-Mutating Floating Selection Preview
`Canvas` SHALL provide `copy_rgba_with_selection_preview` to composite a floating `SelectionBuffer` at a target `Point` into an output RGBA buffer without mutating `self` or `self.is_dirty()`.

#### Scenario: Preview floating selection without dirtying canvas
- GIVEN a clean canvas and a floating `SelectionBuffer`
- WHEN `copy_rgba_with_selection_preview(&mut out, offset, &patch)` runs
- THEN `out` displays the composited patch while `self.as_rgba()` and `self.is_dirty()` remain unchanged
