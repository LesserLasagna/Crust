# Delta Specification: Paint UI — Factory UI Design System

## ADDED Requirements

### Requirement: Factory UI Nocturne Forge Theme Tokens
`crust-app` SHALL apply the dark-only Factory UI `forge` over `nocturne` palette (`GROUND #202538`, `PANEL #292f44`, `VIEWPORT #131726`, `TEXT #e0e4ef`, `TEXT_SECONDARY #a6aab9`, `BORDER_VIOLET #9184d9`, `ACCENT_CORAL #fc6183`, `SPARK #fee484`, `STEEL #7cabcc`, `STATUS_LIVE #e1e49e`, `STATUS_WAITING #ffa44e`, `STATUS_ERROR #ff7a73`) with `4px` frame/button radii, `8px` modal radii, `1px` violet hairlines, and zero drop shadows.

#### Scenario: Apply forge theme visuals to egui context
- GIVEN a headless `egui::Context`
- WHEN `theme::apply_forge_theme(&ctx)` is executed
- THEN `style.visuals.dark_mode` is `true`, `panel_fill` equals `#202538`, `window_fill` equals `#292f44`, `extreme_bg_color` equals `#131726`, `selection.bg_fill` uses `#fc6183`, window/popup shadows are zeroed, and frame/window corner radii match `4` and `8`

#### Scenario: Contrast-safe status and selection styling
- GIVEN active tool buttons, error labels, and selection overlays rendered in `PaintApp`
- WHEN `PaintApp` renders panels, modals, and status messages
- THEN panels use `#202538`/`#292f44`, viewport surround uses `#131726`, section labels use `#fee484`, borders use `#9184d9`, errors use `#ff7a73` on panel/ground surfaces, and no emojis or drop shadows are emitted

### Requirement: Terse Middle-Dot Status Bar and Glyph-With-Word State
`PaintAppState::status_bar_summary` SHALL format factual status segments separated by ` · ` and pair a glyph with a word (`◆ modified` when dirty, `✔ clean` when unmodified) while `window_title()` retains the `*` dirty indicator.

#### Scenario: Clean and dirty status bar formatting
- GIVEN a `PaintAppState` with a clean canvas and after a brush edit
- WHEN `status_bar_summary()` and `window_title()` are evaluated
- THEN `status_bar_summary()` joins cursor, size, tool, zoom, path, and `✔ clean` (or `◆ modified` when dirty) with ` · `, and `window_title()` appends `*` only when dirty
