# Proposal: Contextual Tool Options Panel, Pixel-Dot Brush Presets, Live Stamp Preview, and Outline/Filled Toggles (#210)

## Why

Crust's left sidebar currently renders the same static `STROKE` slider, numeric preset pills, and `Filled shape` checkbox regardless of which tool is active:
1. Active tools that do not use stroke width (`Text`, `Select`, `Fill`, `Eyedropper`) show irrelevant disabled controls instead of tool-appropriate options.
2. Freehand and shape tools lack a live 1:1 stamp preview, a chunky pixel-native pip gauge, visual `10×10` pixel-dot size cards, and crisp pixel-art `Outline`/`Filled` toggles.
3. The color section lacks a one-click `Reset B/W` control (`ActionGlyph::ResetColors`) and a framed `#RRGGBB` hex readout chip.
4. Users cannot opt into a slimmer single-column tool rail paired with a horizontal top context strip to maximize canvas area on wide or short viewports.

## What Changes

- Replace the static `STROKE` sidebar section with a contextual `02 // <TOOL>` options panel (`app/tool_options.rs`) for all 9 tools:
  - `Pencil` / `Eraser` / `Line`: live 1:1 checkerboard stamp preview (with `palette.spark` overflow corner tick when `size > inner`), `[-]` / `[+]` 8-block pixel pip gauge (`[1, 2, 4, 8, 12, 16, 32, 64]`), compact `1..=64 px` `DragValue`, and six `10×10` pixel-dot size cards (`[1, 2, 4, 8, 16, 32]`).
  - `Rect` / `Ellipse`: 2-tile pixel-art segmented toggle (`Outline` / `Filled`) plus the stroke width controls.
  - `Text`: font-size preset tiles (`[8, 16, 24, 32, 48, 64]`, multiples of `GLYPH_HEIGHT = 8`) plus compact `DragValue` labelled `"Text size:"` (keeping `"Font size:"` unique to the `Place Text` overlay), accessible before and during placement.
  - `Select`: 6-action pixel-art grid (`Cut`, `Copy`, `Paste`, `Crop`, `Flip H`, `Flip V`) dispatched via `run_omni_command` for `wasm32` paste parity, with menu-matching enabled states.
  - `Fill` / `Eyedropper`: framed active swatch with `#RRGGBB` hex and `RGB(r, g, b)` telemetry for primary and secondary colors.
- Upgrade `03 // COLORS` with overlapping FG/BG stack, color picker, `Swap` icon button, `Reset B/W` icon button (`ActionGlyph::ResetColors` calling `PaintAppState::reset_colors()`), framed `#RRGGBB` hex chip, and full 16-color `8×2` palette.
- Add five distinct `7×7` `ActionGlyph` bitmaps (`Cut`, `Copy`, `Paste`, `ShapeOutline`, `ShapeFilled`) and `brush_dot_bitmap(preset)` `10×10` symmetric pixel-dot bitmaps in `app/pixel_icons.rs`.
- Add `WorkspaceLayout` (`ContextualSidebar` default, `SlimRailTopStrip` optional) to `UserPreferences` (`interface.workspace_layout`) with a live-previewing `Settings -> Interface` radio selector (`Cancel`/`Escape` reverts, `Save` persists) and horizontally scrollable top strip (`tool_options_strip`) + slim `52.0` pt left rail.
- Extract color mutation helpers from `state.rs` into `state/colors.rs` (keeping `state.rs` well under the 1500-line cap) and add `reset_colors()`.

## Cross-Spec Impact

- `paint-ui`: adds contextual `02 // <TOOL>` tool options, `03 // COLORS` `Reset B/W` and hex readout chip, and `WorkspaceLayout` (`ContextualSidebar` default vs `SlimRailTopStrip`) while strictly preserving `#209`'s `UiTheme` / `DawnSignalis` additions.
- `canvas-core`, `crust-cli`, `crust-api`, `crust-mcp`: unaffected; all underlying drawing, text, selection, color, and transform operations already exist.
- `png-io`, `telemetry`, `release-observability`, `quality-gate`, `factory-pipeline`, `error-insight`, `alerting`, `product-analytics`, `code-review`: unaffected; UI layout and local preferences do not alter PNG output, network rules, or telemetry payloads.

## Surface Parity

- Desktop GUI: renders contextual tool options, pixel-dot brush presets, live stamp preview, `Outline`/`Filled` toggle, `Reset B/W` control, and optional `SlimRailTopStrip` layout with persistence in `$XDG_CONFIG_HOME/crust/preferences.json`.
- WebAssembly: shares the exact same `PaintApp`, `tool_options`, `pixel_icons`, and `UserPreferences` (`localStorage` `crust.preferences.v1`) code on `wasm32-unknown-unknown`, dispatching `Select` actions through `run_omni_command` so browser paste works identically.
- CLI/OpenAPI/MCP: `gui-only:` interactive tool-options layout, pixel-dot presentation, live stamp preview, `Reset B/W` button, and workspace layout preference only affect `crust-app` ergonomics; underlying canvas/tool operations already exist in `crust-core`, `crust-cli`, `openapi/crust-api.yaml`, and `crust-mcp`.
