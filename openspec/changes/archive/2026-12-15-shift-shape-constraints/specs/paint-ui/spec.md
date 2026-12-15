# Delta Specification: Paint UI

## ADDED Requirements

### Requirement: Shift-Constrained Shape Drags
`PaintAppState` SHALL constrain `Line`, `Rect`, and `Ellipse` drags through `constrain_shape_end` while `Shift` is held, applying the identical endpoint to the live `display_rgba()` preview and the shape committed on release, and refreshing the preview when `Shift` changes mid-drag.

#### Scenario: Shift-held preview and commit are identical
- GIVEN `Tool::Rect`, `Tool::Ellipse`, or `Tool::Line` active with `Shift` held
- WHEN `begin_stroke`, `continue_stroke` to an unconstrained endpoint, and `end_stroke` run
- THEN `display_rgba()` shows the square, circle, or 45-degree line before release and the committed canvas pixels equal that preview

#### Scenario: Shift toggled mid-drag updates the preview
- GIVEN an active shape drag
- WHEN `set_shape_constraint` changes from `false` to `true` or back without pointer movement
- THEN it reports the change, marks the texture dirty, and the preview switches between the free and the constrained shape; drags without `Shift` stay unconstrained

#### Scenario: Viewport drag holding Shift commits a square
- GIVEN the rendered application with `Tool::Rect` selected
- WHEN a primary-button drag runs through `render_ui` with `Modifiers::SHIFT` held
- THEN the committed rectangle has equal width and height
