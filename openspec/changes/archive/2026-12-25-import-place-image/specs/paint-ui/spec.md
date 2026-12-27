# Delta Specification: Paint UI

## ADDED Requirements

### Requirement: Import / Place Image onto Existing Canvas
`crust-app` SHALL expose `File -> Import / Place Image...` and Omni Bar `File: Import / Place Image...` on desktop and `wasm32` to decode a PNG without replacing the document, validate `MAX_CANVAS_RGBA_BYTES` and `max_texture_side`, auto-expand with `secondary_color` if larger, and insert it at `(0, 0)` as a movable alpha-composited floating selection that commits as one `"Place Image"` undo step on `Enter`, click outside, or tool switch and cancels on `Escape`.

#### Scenario: Desktop Import / Place Image modal validates PNG and places floating selection
- GIVEN `PaintAppState` with an existing painted canvas
- WHEN `File -> Import / Place Image...` (or Omni Bar `File: Import / Place Image...`) opens `ActiveModal::PlaceImagePath` and a valid PNG path is confirmed
- THEN the modal closes, the decoded PNG appears at `(0, 0)` as a floating selection using `copy_rgba_with_composite_preview` (preserving underlying canvas pixels under transparent regions), and an invalid or oversized PNG keeps the modal open with an inline error without mutating the canvas or history

#### Scenario: Placing a larger PNG auto-expands canvas and supports Escape cancel and single Undo
- GIVEN a `10x10` painted canvas and a `20x15` PNG imported via `Import / Place Image...`
- WHEN the PNG is placed, moved, and either canceled with `Escape` or committed with `Enter` / click outside followed by `Undo`
- THEN `Escape` discards the floating selection and restores the original `10x10` canvas without pushing history, while committing auto-expands exposed pixels with `secondary_color`, composites the placed image, and a single `Undo` restores the original `10x10` canvas

#### Scenario: WebAssembly Import / Place Image queues browser file picker and decodes client-side
- GIVEN `PaintAppState` on `wasm32`
- WHEN `File -> Import / Place Image...` or Omni Bar `File: Import / Place Image...` is triggered and `place_png_bytes` receives PNG bytes from `WebFileIntent::PlacePicker`
- THEN `place_png_bytes` decodes via `Canvas::from_png_bytes` with zero network calls, inserts the alpha-composited floating selection identically to desktop, and surfaces decode or budget errors in `status_message` without mutating the canvas
