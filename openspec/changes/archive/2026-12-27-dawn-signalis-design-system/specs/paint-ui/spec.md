## ADDED Requirements

### Requirement: Dual Theme Selection with Dawn Signalis Default
`crust-app` SHALL support `UiTheme::DawnSignalis` (default) and `UiTheme::NocturneForge` in `UserPreferences` (`interface.theme`, defaulting omitted v1 JSON to `DawnSignalis`) with a `Settings -> Interface` selector that previews live and reverts on `Cancel`/`Escape`. `DawnSignalis` SHALL use exact `v1.1` WCAG AA tokens (`#161925`, `#1F2436`, `#0D101A`, `#2C324B`, `#E8ECF5`, `#9EA6BE`, `#687296`, `#323952`, `#A7A1DB`, `#FC6183`, `#FEE484`, `#7CABCC`, `#E1E49E`, `#FFA44E`, `#FF667A`).

#### Scenario: Omitted theme field loads Dawn Signalis and switching previews live
- GIVEN a v1 preferences JSON payload without `interface.theme` and an open `Settings -> Interface` tab
- WHEN preferences are loaded, the user selects `Nocturne Forge`, and either cancels or saves
- THEN omitted JSON defaults to `UiTheme::DawnSignalis`, switching updates the live `egui::Context` visuals immediately, `Cancel`/`Escape` restores `DawnSignalis`, and `Save` persists `NocturneForge`

### Requirement: Sharp Pixel Geometry, Corner Brackets, and Two-Tone Handles
When `DawnSignalis` is active, `crust-app` SHALL use `0px` frame and modal radii (`radius_frame = 0`, `radius_modal = 0`) and draw `paint_corner_brackets` L-reticles on selected tool tiles, modal windows, and the canvas viewport frame. Across both themes, `crust-app` SHALL render canvas and selection resize handles as `0px` two-tone high-contrast squares.

#### Scenario: Dawn Signalis applies zero radii, corner brackets, and two-tone square handles
- GIVEN `UiTheme::DawnSignalis` or `UiTheme::NocturneForge` active in `PaintApp`
- WHEN chrome, modals, the viewport, and canvas or selection resize handles render
- THEN `DawnSignalis` uses `0px` frame/modal radii and L-reticle corner brackets on selected tool tiles, modals, and the canvas border, while both themes draw `0px` two-tone outer/inner resize handles

### Requirement: Parameterized 7x7 Chrome Glyph Kit Without Hack Fallback
`pixel_icons.rs` SHALL expose `paint_bitmap_with` (cell size and optional `'*'` accent color) and `7×7` `ActionGlyph` bitmaps (`ZoomIn`, `ZoomOut`, `ZoomFit`, `PixelGrid`, `ChevronDown`, `ChevronUp`, `OmniBar`, `ResetColors`, `Plus`, `Minus`, `Clean`, `Modified`, and selection/transform glyphs). `chrome.rs` and `timeline.rs` SHALL paint these bitmaps instead of raw Unicode chrome glyphs (status AccessKit labels use `"modified"`/`"clean"`), and `theme.rs` SHALL drop the `"Hack"` font fallback.

#### Scenario: Chrome glyphs render as distinct 7x7 bitmaps without Hack fallback
- GIVEN `PaintApp` applying `theme::apply_theme` and rendering top, bottom, and timeline chrome
- WHEN inspecting `theme_font_definitions()` and `ActionGlyph` bitmaps
- THEN `"Hack"` is absent from proportional font fallbacks (keeping built-in monospace intact), every `ActionGlyph` bitmap is distinct and non-empty at `7×7`, and zoom, status, and timeline buttons paint pixel bitmaps without raw Unicode chrome glyphs

### Requirement: Quiet Borderless Menu Bar and Right-Aligned Shortcut Hints
`crust-app` SHALL render top menu triggers (`File`, `Edit`, `Image`, `View`, `Help`) transparent and borderless at rest, highlighting with `surface_hover` and `accent_lavender` on hover or open, and SHALL render dropdown items through a shared helper showing right-aligned `steel` monospace shortcut hints matching Omni Bar styling.

#### Scenario: Resting menu triggers are borderless and dropdowns right-align shortcut hints
- GIVEN `PaintApp` with the top menu bar rendered and a menu such as `Edit` or `View` open
- WHEN inspecting resting triggers, hovered/open triggers, and dropdown items
- THEN resting triggers emit no frame stroke or panel fill, hovered/open triggers highlight with `surface_hover` and `accent_lavender`, and command items align `steel` monospace shortcut hints to the right edge while preserving command accessible labels

## MODIFIED Requirements

### Requirement: Factory UI Nocturne Forge Theme Tokens
`crust-app` SHALL keep `NocturneForge` tokens (`GROUND #202538`, `PANEL #292f44`, `VIEWPORT #131726`, `TEXT #e0e4ef`, `TEXT_SECONDARY #a6aab9`, `BORDER_VIOLET #9184d9`, `ACCENT_CORAL #fc6183`, `SPARK #fee484`, `STEEL #7cabcc`, `STATUS_LIVE #e1e49e`, `STATUS_WAITING #ffa44e`, `STATUS_ERROR #ff7a73`, `4px`/`8px` radii) selectable via `UiTheme::NocturneForge`, while defaulting to `UiTheme::DawnSignalis` (`0px` radii, corner brackets, zero drop shadows).

#### Scenario: Apply forge theme visuals to egui context
- GIVEN a headless `egui::Context`
- WHEN `theme::apply_theme(&ctx, UiTheme::NocturneForge)` is executed
- THEN `style.visuals.dark_mode` is `true`, `panel_fill` equals `#202538`, `window_fill` equals `#292f44`, `extreme_bg_color` equals `#131726`, `selection.bg_fill` uses `#fc6183`, window/popup shadows are zeroed, and frame/window corner radii match `4` and `8`

#### Scenario: Contrast-safe status and selection styling
- GIVEN active tool buttons, error labels, and selection overlays rendered in `PaintApp`
- WHEN `PaintApp` renders panels, modals, and status messages under `UiTheme::NocturneForge` or `UiTheme::DawnSignalis`
- THEN panels use the active palette's `ground`/`panel`, viewport surround uses `viewport`, section labels use `spark`, errors use `status_error` (`#FF667A` in `DawnSignalis`, `#ff7a73` in `NocturneForge`), and no emojis or drop shadows are emitted

### Requirement: Quiet Resting Chrome Dividers
`crust-app` SHALL use the active palette's `border_subtle` (`#323952` in `DawnSignalis`, `#3a415c` in `NocturneForge`) for resting inner tool tiles, brush presets, resting palette cells, and panel dividers while preserving `border_violet` (`#687296` in `DawnSignalis`, `#9184d9` in `NocturneForge`) on modals, the canvas frame, and widget defaults.

#### Scenario: Resting chrome uses subtle slate dividers
- GIVEN unselected tool tiles, brush preset pills, palette swatches, and panel edges in `PaintApp`
- WHEN `PaintApp` renders the resting workspace chrome in either theme
- THEN resting inner controls and panel dividers draw `1px` hairlines in `palette.border_subtle` (`#323952` or `#3a415c`) while hover, focus, active selection, canvas, and modal borders highlight clearly

### Requirement: Menu Bar and Dropdown Item Hover Highlight
`crust-app` SHALL highlight hovered menu bar headers and dropdown menu items with the active palette's `surface_hover` (distinct from `ground` and `panel`), an `accent_lavender` hover stroke, and `text` foreground, and render active `widgets.open` headers with `surface_hover` weak fill and `accent_lavender` border while keeping resting triggers borderless.

#### Scenario: Hovered and open menu widgets visibly contrast with menu bar and dropdown surfaces
- GIVEN `visuals_for(theme)` applied to the `crust-app` `egui::Context` for either `UiTheme::DawnSignalis` or `UiTheme::NocturneForge`
- WHEN inspecting `widgets.hovered` and `widgets.open` alongside `palette.ground` and `palette.panel`
- THEN `palette.surface_hover` differs from both `ground` and `panel`, `widgets.hovered.weak_bg_fill` and `widgets.hovered.bg_fill` equal `surface_hover` with `accent_lavender` stroke and `text` foreground, and `widgets.open` uses `surface_hover` weak fill and `accent_lavender` stroke

### Requirement: Application Settings Modal and Shortcut
`crust-app` SHALL expose `Settings...` (`Edit -> Settings...` and `Ctrl+,` / `ShortcutCommand::OpenSettings`, ignored behind open modals and text inputs) styled with the active theme palette across four sections (**Canvas & Defaults**, **History**, **Interface** including the theme selector, **Privacy & Telemetry**), validating numeric fields before saving and closing cleanly on `Cancel` or `Escape` without mutating active preferences.

#### Scenario: Ctrl+, and Edit menu open Settings and switch sections
- GIVEN `PaintApp` with no modal open
- WHEN `Ctrl+,` is pressed or `Edit -> Settings...` is clicked and the user switches between `Canvas & Defaults`, `History`, `Interface`, and `Privacy & Telemetry`
- THEN `ActiveModal::Settings` opens, displays the configured defaults and keyboard shortcuts overview, suppresses canvas shortcuts while open, preserves any deferred document action (`pending_after_save` / `pending_dropped_file`) on open and close (matching `OmniBar`; an unrelated background browser save keeps it open while a deferred continuation takes over on completion), and closes on `Escape` or `Cancel` without modifying active preferences

#### Scenario: Settings validation rejects out-of-range fields and Save applies valid changes
- GIVEN an open `ActiveModal::Settings` dialog
- WHEN invalid dimensions (`0`, `> 16384`, above the 64 MiB startup memory budget, or edited to exceed the renderer texture limit), brush size (`0` or `> 64`), pixel-grid threshold (`< 2.0` or `> 16.0`), or history limit (`0` or `> 512`) are submitted vs valid values
- THEN invalid inputs keep the modal open with an inline error and unchanged preferences, while valid inputs update live state (brush size, pixel-grid toggle/threshold, history capacity, compact chrome / shortcut-hints flags, active theme, and defaults for `New Canvas`), persist preferences, and close the modal; stored default dimensions already above the renderer texture limit do not block saving unrelated settings until they are edited, and any popup left open behind a newly opened modal (color picker, menu) is closed

#### Scenario: Settings modal switches themes live and reverts on Cancel or Escape
- GIVEN an open `ActiveModal::Settings` dialog on the `Interface` tab
- WHEN the user switches between `Dawn × Signalis` and `Nocturne Forge` and presses `Escape`, clicks `Cancel`, or clicks `Save`
- THEN the live `egui::Context` updates immediately during preview, `Escape` or `Cancel` restores the previously saved theme without persisting changes, and `Save` applies and persists the selected theme

### Requirement: Omni Bar Command Palette
`crust-app` SHALL expose a keyboard-first Omni Bar (`Ctrl+K`, `Ctrl+Shift+P`, `View -> Command Palette...`; ignored behind open modals and focused text inputs) as a centered `ActiveModal::OmniBar` overlay styled with the active theme palette on desktop and `wasm32` that fuzzy-searches tool, file, edit/history, view, image-transform, and Settings commands with shortcut hints and runs the chosen command through the same dispatch path as its shortcut or menu entry.

#### Scenario: Ctrl+K opens the Omni Bar with the search input focused and blocks canvas shortcuts
- GIVEN `PaintApp` with no modal open and no text input focused
- WHEN `Ctrl+K` or `Ctrl+Shift+P` is pressed, or `View -> Command Palette...` is clicked
- THEN `ActiveModal::OmniBar` opens with an empty query listing every indexed command, keyboard focus stays in the search input, canvas and tool shortcuts are suppressed while it is open, and background chrome controls are disabled

#### Scenario: Typing fuzzy-filters commands and Up/Down/Enter execute the highlighted command
- GIVEN an open Omni Bar
- WHEN the user types a case-insensitive query whose characters appear in order in a command's label or its `Category: Label` row title (for example `flip h`, `rot`, or `tool: pen`), moves the highlight with `Up` / `Down` (wrapping at both ends), and presses `Enter` or clicks a row
- THEN only matching commands remain, ranked with contiguous and earlier label matches first and the highlight reset to the best match after each query edit, and the highlighted command runs exactly once after the Omni Bar closes (a command that opens another modal such as `Settings` replaces the Omni Bar), while `Enter` with no matches leaves the Omni Bar open and the document unchanged

#### Scenario: Escape or clicking outside dismisses the Omni Bar without side effects
- GIVEN an open Omni Bar with any query and highlight
- WHEN `Escape` is pressed or the pointer clicks outside the Omni Bar
- THEN the Omni Bar closes without executing a command and leaves the canvas, history, tool, selection, any open `Place Text` draft (inert behind the Omni Bar), any deferred document action, and preferences unchanged

#### Scenario: Escape dismissing the Omni Bar followed by a fresh Enter places the text draft
- GIVEN an open `Place Text` draft behind an open Omni Bar
- WHEN `Escape` dismisses the Omni Bar and a fresh `Enter` (not an auto-repeat) arrives in the same frame, with or without intervening text
- THEN the Omni Bar closes, any intervening text applies to the draft, and the fresh `Enter` commits and closes the draft, while an auto-repeat `Enter` leaves the draft open

#### Scenario: A held Enter runs one command and commits nothing else
- GIVEN an open Omni Bar over an open `Place Text` draft or a floating selection
- WHEN `Enter` is pressed and held so the key auto-repeats after the highlighted command ran
- THEN the command runs once, the auto-repeats neither place the text nor commit the floating selection, and a fresh `Enter` press does

#### Scenario: Focus returns to the Place Text draft
- GIVEN an open `Place Text` draft behind the Omni Bar or a modal
- WHEN the Omni Bar or modal closes and the draft is still open
- THEN the `Text:` field has keyboard focus again and typing continues in the draft

#### Scenario: Only unmodified arrows navigate and the whole row is clickable
- GIVEN an open Omni Bar with several matching commands
- WHEN `Shift` or `Alt` is held with `Up` / `Down`, several unmodified arrows arrive in one frame, or a row's shortcut hint is clicked
- THEN modified arrows leave the highlight unchanged, unmodified arrows move it by their net count after any typing of that frame, and a click anywhere across the row from its title to its hint runs that command with zero unclickable gap between them

#### Scenario: Narrow viewports fit every Omni Bar row without overflow
- GIVEN a viewport narrower than `270` pt with the Omni Bar open
- WHEN commands with wide shortcut hints (such as `Ctrl+Y / Ctrl+Shift+Z`) or long titles render
- THEN every row stays contained within the palette width without horizontal overflow and the title button remains flush against its shortcut hint

#### Scenario: The command index covers tools, file, edit, view, transforms, and Settings
- GIVEN an open Omni Bar with an empty query
- WHEN the command list is inspected
- THEN it lists tool selection (Select, Pencil, Eraser, Fill, Line, Rect, Ellipse, Eyedropper, Text), file operations (New, Open, Save, Save As), edit/history (Undo, Redo, Cut, Copy, Paste, Delete Selection, Clear Canvas, Resize Canvas), view (Zoom In, Zoom Out, Reset Zoom 100%, Toggle Pixel Grid), image transforms (Rotate 90° CW/CCW, Rotate 180°, Flip Horizontal/Vertical, Invert Colors), and application commands (Settings, About), each with its shortcut hint from the canonical bindings where one exists, and browser-reserved chords that never reach the page on `wasm32` stay reachable through the `View` menu entry

#### Scenario: Omni Bar follows active theme palette and corner brackets
- GIVEN `ActiveModal::OmniBar` opened under `DawnSignalis` or `NocturneForge`
- WHEN the command palette renders
- THEN it uses `palette.modal_frame()`, draws corner brackets when `palette.use_corner_brackets` is true, and highlights the selected row using `palette.surface_hover` and `palette.accent_lavender` with `palette.steel` monospace shortcut hints
