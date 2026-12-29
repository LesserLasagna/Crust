## ADDED Requirements

### Requirement: Brush Tip Shape Selector and Live Preview
`crust-app` SHALL display five brush tip selector cards (`RND`, `SQR`, `1PX`, `DMD`, `DTH`) in `02 // BRUSH` across both `ContextualSidebar` and `SlimRailTopStrip` on desktop and `wasm32`, render the 1:1 stamp preview via `crust_core::for_each_brush_stamp_pixel`, preserve stored `size` when `Pixel1px` is active, keep `Rect`/`Ellipse` outlines circular, and maintain WCAG AAA contrast.

#### Scenario: Selecting brush tip updates preview and stroke without altering stored size in 1PX mode
- GIVEN `PaintApp` with `Tool::Pencil` and brush size `5` on desktop or `wasm32`
- WHEN the user selects `1PX`, paints a point, and switches back to `SQR`
- THEN `1PX` paints a single pixel and previews `1x1` while stored brush size remains `5`, and switching to `SQR` restores a `5x5` square preview and stroke

#### Scenario: Shape tool outlines remain circular regardless of active brush tip
- GIVEN `PaintApp` with `BrushTip::Square` or `BrushTip::Dither` active
- WHEN `Tool::Rect` or `Tool::Ellipse` draws an outline
- THEN `PaintAppState` commits the outline using a circular `StrokeStyle` without applying the freehand brush tip
