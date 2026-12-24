# Delta Specification: Paint UI

## ADDED Requirements

### Requirement: Renderer Texture Bounds Guard
`crust-app` SHALL validate canvas dimensions against the active renderer's `max_texture_side` limit (capped at `MAX_PNG_DIMENSION`) and exact RGBA byte length before calling `ctx.load_texture` or updating the canvas texture handle, clearing stale textures, logging a warning, and displaying a non-panicking error state when oversized.

#### Scenario: Oversized canvas skips GPU texture upload safely
- GIVEN a `PaintApp` whose canvas width or height exceeds `max_texture_side` or `MAX_PNG_DIMENSION`
- WHEN `render_ui` runs `sync_texture`
- THEN no panic occurs, any stale texture handle is cleared, `status_message` and the viewport surface a descriptive error, and the app remains interactive

#### Scenario: Shrinking back within texture bounds restores rendering
- GIVEN a `PaintApp` in the oversized texture error state
- WHEN the canvas is replaced or resized within `max_texture_side` and `MAX_PNG_DIMENSION`
- THEN `sync_texture` uploads the valid texture and clears the error state
