# Delta Specification: Canvas Core

## MODIFIED Requirements

### Requirement: Pixel Access, Dirty Tracking, Clear, and Resize
`Canvas` SHALL support bounds-safe pixel reads and writes, explicit `dirty` tracking, full-canvas `clear`, top-left-preserving `resize`, and `ResizeMode` (`Crop`, `Stretch`) with nearest-neighbor `resize_stretch` matching integer floor mapping (`src = dst * old / new`).

#### Scenario: Out-of-bounds pixel writes are safe no-ops
- GIVEN an initialized clean canvas
- WHEN `set_pixel` is called with negative coordinates or coordinates `>= width` or `>= height`
- THEN `set_pixel` returns `false` and leaves `is_dirty()` unchanged

#### Scenario: Resize preserves overlapping pixels and fills exposed area
- GIVEN a canvas with painted pixels and a target `(new_width, new_height)`
- WHEN `Canvas::resize` is called with different valid dimensions
- THEN overlapping top-left pixels are preserved, newly exposed pixels equal `fill`, and `is_dirty()` becomes `true`

#### Scenario: Nearest-neighbor stretch resamples canvas cleanly
- GIVEN a canvas with painted pixels and valid target `(new_width, new_height)`
- WHEN `Canvas::resize_stretch` is called with different dimensions
- THEN each destination pixel `(x, y)` copies source `(x * old_w / new_w, y * old_h / new_h)` and `is_dirty()` becomes `true`, while invalid dimensions return `CanvasError` without mutating state

#### Scenario: Same-dimension resize is a no-op
- GIVEN a clean canvas of size `(w, h)`
- WHEN `Canvas::resize(w, h, fill)` or `Canvas::resize_stretch(w, h)` is called
- THEN it returns `Ok(())` and leaves `is_dirty()` unchanged
