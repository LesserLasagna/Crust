# Delta Specification: Paint UI

## ADDED Requirements

### Requirement: Image Menu and History-Tracked Image Transformations
`crust-app` SHALL expose `Rotate 90° CW`, `Rotate 90° CCW`, `Rotate 180°`, `Flip Horizontal`, `Flip Vertical`, and `Invert Colors` in an `Image` top-level menu, pushing pre-edit snapshots onto `History` for whole-canvas transforms and transforming the active selection patch (floating on first transform) when a selection is present.

#### Scenario: Whole-canvas rotation updates dimensions and supports Undo/Redo
- GIVEN a `PaintAppState` with a rectangular canvas and no active selection
- WHEN `apply_transform(ImageTransform::Rotate90Cw)` runs and `undo()` then `redo()` are invoked
- THEN canvas dimensions swap on transform, `undo()` restores both original dimensions and pixels, and `redo()` reapplies the rotated canvas

#### Scenario: Active selection transform operates on selection pixels without resizing canvas
- GIVEN an active rectangular selection on a canvas
- WHEN `PaintAppState::apply_transform` runs (e.g. `InvertColors`, `FlipHorizontal`, or `Rotate90Cw`)
- THEN the selection pixels lift into a floating selection transformed in place while canvas dimensions remain unchanged, and committing or cancelling follows standard floating selection history semantics
