## ADDED Requirements

### Requirement: Dual Theme Selection with Dawn Signalis Default
`crust-app` SHALL support `UiTheme::DawnSignalis` (default) and `UiTheme::NocturneForge` in `UserPreferences` (`interface.theme`, defaulting omitted v1 JSON to `DawnSignalis`) with a `Settings -> Interface` selector that previews live and reverts on `Cancel`/`Escape`. `DawnSignalis` SHALL use exact `v1.1` WCAG AA tokens (`#161925`, `#1F2436`, `#0D101A`, `#2C324B`, `#E8ECF5`, `#9EA6BE`, `#687296`, `#323952`, `#A7A1DB`, `#FC6183`, `#FEE484`, `#7CABCC`, `#E1E49E`, `#FFA44E`, `#FF667A`).

#### Scenario: Omitted theme field loads Dawn Signalis and switching previews live
- GIVEN a v1 preferences JSON payload without `interface.theme` and an open `Settings -> Interface` tab
- WHEN preferences are loaded, the user selects `Nocturne Forge`, and either cancels or saves
- THEN omitted JSON defaults to `UiTheme::DawnSignalis`, switching updates the live `egui::Context` visuals immediately, `Cancel`/`Escape` restores `DawnSignalis`, and `Save` persists `NocturneForge`

### Requirement: Sharp Pixel Geometry, Corner Brackets, and Two-Tone Handles
When `DawnSignalis` is active, `crust-app` SHALL use `0px` frame and modal radii (`radius_frame = 0`, `radius_modal = 0`), draw `paint_corner_brackets` L-reticles on selected tool tiles, modal windows, and the canvas viewport frame, and render canvas and selection resize handles as `0px` two-tone high-contrast squares.

#### Scenario: Dawn Signalis applies zero radii, corner brackets, and two-tone square handles
- GIVEN `UiTheme::DawnSignalis` active in `PaintApp`
- WHEN chrome, modals, the viewport, and canvas or selection resize handles render
- THEN frame and modal corner radii equal `0`, L-reticle corner brackets frame selected tool tiles, modals, and the canvas border, and resize handles draw `0px` two-tone outer/inner squares

### Requirement: Parameterized 7x7 Chrome Glyph Kit Without Hack Fallback
`pixel_icons.rs` SHALL expose `paint_bitmap_with` (cell size and optional `'*'` accent color) and `7×7` `ActionGlyph` bitmaps (`ZoomIn`, `ZoomOut`, `ZoomFit`, `PixelGrid`, `ChevronDown`, `ChevronUp`, `OmniBar`, `ResetColors`, `Plus`, `Minus`, `Clean`, `Modified`, and selection/transform glyphs). `chrome.rs` and `timeline.rs` SHALL paint these bitmaps instead of raw Unicode chrome glyphs while keeping accessible labels, and `theme.rs` SHALL drop the `"Hack"` font fallback.

#### Scenario: Chrome glyphs render as distinct 7x7 bitmaps without Hack fallback
- GIVEN `PaintApp` applying `theme::apply_theme` and rendering top, bottom, and timeline chrome
- WHEN inspecting `FontDefinitions` and `ActionGlyph` bitmaps
- THEN `"Hack"` is absent from proportional font fallbacks, every `ActionGlyph` bitmap is distinct and non-empty at `7×7`, and zoom, status, and timeline buttons paint pixel bitmaps while keeping existing accessible labels

### Requirement: Quiet Borderless Menu Bar and Right-Aligned Shortcut Hints
`crust-app` SHALL render top menu triggers (`File`, `Edit`, `Image`, `View`, `Help`) transparent and borderless at rest, highlighting with `surface_hover` and `accent_lavender` on hover or open, and SHALL render dropdown items through a shared helper showing right-aligned `steel` monospace shortcut hints matching Omni Bar styling.

#### Scenario: Resting menu triggers are borderless and dropdowns right-align shortcut hints
- GIVEN `PaintApp` with the top menu bar rendered and a menu such as `Edit` or `View` open
- WHEN inspecting resting triggers, hovered/open triggers, and dropdown items
- THEN resting triggers emit no frame stroke or panel fill, hovered/open triggers highlight with `surface_hover` and `accent_lavender`, and command items align `steel` monospace shortcut hints to the right edge while preserving command accessible labels
