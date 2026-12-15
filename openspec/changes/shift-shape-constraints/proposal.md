# Proposal: Shift Constraints for Shape Tools

## Why

GitHub issue `#3` asks for classic Paint precision drawing: holding `Shift` while dragging `Line`, `Rect`, or `Ellipse` constrains the shape to a 45-degree line, a perfect square, or a perfect circle.

## What Changes

- Add pure-Rust coordinate math in `crates/crust-core` (`constrain_shape_end`) that maps a raw drag endpoint to a constrained endpoint for a given `Tool`:
  - `Tool::Rect` and `Tool::Ellipse`: equal absolute horizontal and vertical span (square bounding box) in the drag direction.
  - `Tool::Line`: endpoint snapped to the nearest 45-degree increment (horizontal, vertical, or diagonal).
  - Every other tool: endpoint returned unchanged.
- Track the `Shift` modifier in `crates/crust-app`'s `PaintAppState` and apply the same constrained endpoint to both the live preview (`display_rgba`) and the committed shape on release (`end_stroke`). Pressing or releasing `Shift` mid-drag updates the preview immediately.

Affected crates: `crust-core`, `crust-app`. No new Cargo dependencies and no `deny.toml` license impact.

## Out of Scope

- Constraining `Select` marquees, `Pencil`, or `Eraser` strokes.
- Drawing shapes from the center (`Alt`/`Ctrl` modifiers) or arbitrary angle snapping steps.
- Any new toolbar control or configuration for the constraint.
