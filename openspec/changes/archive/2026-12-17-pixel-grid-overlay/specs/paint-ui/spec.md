# Delta Specification: Paint UI

## ADDED Requirements

### Requirement: Pixel Grid Toggle and Shortcut
`PaintAppState` SHALL hold `show_pixel_grid` (default `false`), flipped by `toggle_pixel_grid`, by `Ctrl+G` (`ShortcutCommand::TogglePixelGrid`), and by the `View -> Pixel Grid (Ctrl+G)` checkbox. `Ctrl+G` MUST be ignored while a modal is open or a text field has focus, and plain `G` MUST keep selecting `Fill`.

#### Scenario: Ctrl+G and the View menu toggle the grid
- GIVEN a default application with `show_pixel_grid` set to `false`
- WHEN `Ctrl+G` is pressed and then `View -> Pixel Grid (Ctrl+G)` is clicked
- THEN `show_pixel_grid` becomes `true` with status `Pixel grid on`, then `false` with status `Pixel grid off`

#### Scenario: Ctrl+G is ignored while a modal is open
- GIVEN an open modal dialog
- WHEN `Ctrl+G` is pressed
- THEN `show_pixel_grid` is unchanged and the modal stays open

### Requirement: Pixel Grid Zoom Threshold and Crisp Rendering
`crust-app` SHALL draw the pixel grid only when `pixel_grid_visible()` holds (`show_pixel_grid` and `zoom >= 4.0`), as lines one physical pixel wide snapped to physical pixel centers at every interior canvas pixel boundary inside the visible viewport, above the canvas image and below the selection outline.

#### Scenario: Grid visibility follows the 400 percent threshold
- GIVEN `show_pixel_grid` set to `true`
- WHEN zoom is `2.0`, just below `4.0`, `4.0`, `8.0`, or `16.0`
- THEN `pixel_grid_visible()` is `false` below `4.0` and `true` at `4.0` and above, and is always `false` while `show_pixel_grid` is `false`

#### Scenario: Only visible interior boundaries are drawn
- GIVEN a canvas axis of `len` pixels at zoom `z` and a visible span of the viewport
- WHEN grid line positions are computed
- THEN they are `origin + i * z` for `i` in `1..len` limited to the visible span, and a 1-pixel axis or an empty span yields no lines

### Requirement: Pixel Grid Is Display-Only
Toggling or drawing the pixel grid MUST NOT change `Canvas` pixels, `display_rgba()`, undo history, the dirty flag, an open text entry, shape preview, or floating selection, or any saved PNG.

#### Scenario: Grid never reaches canvas pixels or PNG output
- GIVEN a canvas with edits at zoom `8.0`
- WHEN the grid is toggled on and a frame is rendered, and then the document is saved as PNG
- THEN canvas bytes, `display_rgba()`, history depth, and dirty state after toggling and rendering equal their values before the toggle, and the reloaded PNG pixels equal the canvas pixels
