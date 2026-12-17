# Proposal: Pixel Grid Overlay at High Zoom

## Why

GitHub issue `#4` asks for a crisp 1-pixel grid drawn between canvas pixels when the viewport is zoomed to `400%` or more, so pixel-art edits can be placed precisely. Classic pixel editors offer this as a view toggle.

## What Changes

- Add `PaintAppState::show_pixel_grid` (default `false`), `toggle_pixel_grid()`, and `pixel_grid_visible()` (`show_pixel_grid && zoom >= 4.0`) in `crates/crust-app`.
- Add `ShortcutCommand::TogglePixelGrid`, bound to `Ctrl+G`, and a checked `View -> Pixel Grid (Ctrl+G)` menu entry. Both follow the existing modal and text-focus shortcut suppression.
- Paint the grid in the viewport as screen-space line shapes, one physical pixel wide and snapped to physical pixel centers, at every interior pixel boundary inside the visible viewport. The grid is drawn above the canvas texture and below the selection outline.
- The grid never touches `Canvas` pixels, `display_rgba()`, undo history, the dirty flag, or saved PNG files.

Affected crates: `crust-app` only. No new Cargo dependencies and no `deny.toml` license impact. `openapi/crust-api.yaml`, `crust-cli`, and `crust-mcp` are unchanged.

## Out of Scope

- Configurable grid color, spacing, or thresholds, and tile or ruler grids.
- Persisting the toggle across application restarts.
- Grid lines on the outer canvas border (the existing hairline viewport border already marks it).
- Exposing the toggle through `crust-api`, `crust-cli`, or `crust-mcp` (see Surface Parity).

## Cross-Spec Impact

- `paint-ui`: adds three requirements (`Pixel Grid Toggle and Shortcut`, `Pixel Grid Zoom Threshold and Crisp Rendering`, `Pixel Grid Is Display-Only`). The existing `Classic Paint Layout and Crisp Pixel Viewport` zoom range `[0.25, 16.0]` and presets are unchanged; the grid appears at the `400%`, `800%`, and `1600%` presets. `Keyboard Shortcuts with Modal Input Suppression` still holds: `Ctrl+G` is ignored while a modal is open. Plain `G` keeps selecting `Fill`. `Headless-Testable Application State Separation` holds: the toggle and threshold live in `PaintAppState`. `Factory UI Nocturne Forge Theme Tokens` holds: the grid color is derived from `TEXT_SECONDARY` with no shadows.
- `canvas-core` and `png-io`: unaffected; the grid is never rasterized into a `Canvas` and never reaches `save_png`.
- `crust-api`, `crust-cli`, `crust-mcp`: unaffected; `/v1/state`, `/v1/view/zoom`, and `/v1/canvas/png` keep their contracts, and the PNG they return never contains grid lines.
- `telemetry`, `error-insight`, `release-observability`, `alerting`, `product-analytics`: unaffected; the toggle records no telemetry event and adds no feature flag.
- `factory-pipeline`, `code-review`: unaffected; this change follows the existing spec-first flow.

## Surface Parity

- gui-only: the pixel grid is a screen-space overlay of the interactive desktop viewport in `crust-app`. It never changes document pixels, history, or PNG output, so `crust-cli`, `openapi/crust-api.yaml`, and `crust-mcp` (which operate on document state and PNG bytes with no rendered viewport) have nothing to display or return. Their canvas, view, and PNG behavior is unchanged.
