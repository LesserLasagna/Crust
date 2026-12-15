# Delta Specification: Canvas Core

## ADDED Requirements

### Requirement: Shift-Constrained Shape Endpoints
`crust-core` SHALL provide `constrain_shape_end(tool, start, end)` returning an endpoint whose horizontal and vertical spans from `start` both equal `max(|dx|, |dy|)` for `Rect` and `Ellipse`, the endpoint snapped to the nearest 45-degree direction for `Line`, and `end` unchanged for other tools, saturating at `i32` bounds without panicking.

#### Scenario: Rect and Ellipse endpoints form a square in the drag direction
- GIVEN `Tool::Rect` or `Tool::Ellipse`, a `start` point, and an `end` point in any quadrant, including a purely horizontal or vertical drag
- WHEN `constrain_shape_end` is called
- THEN both spans equal `max(|dx|, |dy|)`, each axis keeps the sign of its delta (a zero delta grows positive), and a zero-length drag returns `start`

#### Scenario: Line endpoint snaps to the nearest 45-degree increment
- GIVEN `Tool::Line` and drags in each of the eight compass directions and near the 22.5-degree boundaries
- WHEN `constrain_shape_end` is called
- THEN angles below 22.5 degrees snap horizontal, above 67.5 degrees snap vertical, others snap to a diagonal of span `max(|dx|, |dy|)`, and a zero-length drag returns `start`

#### Scenario: Non-shape tools and extreme coordinates are safe
- GIVEN a non-shape tool, or a shape drag whose constrained endpoint would exceed the `i32` range
- WHEN `constrain_shape_end` is called
- THEN non-shape tools return `end` unchanged and out-of-range coordinates saturate at `i32::MIN` or `i32::MAX`
