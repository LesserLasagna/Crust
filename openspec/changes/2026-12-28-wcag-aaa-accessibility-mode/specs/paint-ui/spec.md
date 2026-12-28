## ADDED Requirements

### Requirement: WCAG AAA Dark and Light Accessibility Themes
`crust-app` SHALL support `UiTheme::A11yDark` (`dark_mode: true`, `"a11y_dark"`, `"A11y Dark (AAA)"`) and `UiTheme::A11yLight` (`dark_mode: false`, `"a11y_light"`, `"A11y Light (AAA)"`) using the Figma Page `08` WCAG 2.1 AAA token matrices (`0px` radii, `use_corner_brackets: false`) and a dedicated `ThemePalette.text_inverse` token replacing `palette.viewport` on accent fills while keeping `DawnSignalis` and `NocturneForge` defaults intact.

#### Scenario: A11y Dark and Light palettes satisfy WCAG AAA contrast and use text_inverse
- GIVEN `ThemePalette::a11y_dark()` and `ThemePalette::a11y_light()` applied to an `egui::Context`
- WHEN contrast ratios, `dark_mode`, corner radii, and accent button foregrounds are inspected
- THEN `A11yDark` has `dark_mode == true` and `A11yLight` has `dark_mode == false`, both use `0px` radii without corner brackets, text/status/spark/steel tokens reach `>= 7.22:1` on both `ground` and `panel`, `border_subtle` reaches `>= 4.67:1`, and accent fills use `palette.text_inverse` (`>= 7.39:1`)

### Requirement: Accessibility Settings Controls, Readable Sans Floor, and Large Targets
`crust-app` SHALL add `SettingsSection::Accessibility` with a master `Accessible UI mode (WCAG AAA high contrast)` toggle (coupling all three flags and switching non-A11y/A11y theme polarity), quick `A11y Dark (AAA)` / `A11y Light (AAA)` selectors, and granular toggles for offline readable sans (`FontFamily::Proportional`, `>= 12.0` pt floor) and `>= 28×28` pt targets across chrome, tool options, menu items, and `PALETTE_16` (`4×4` sidebar grid, `28×28` top strip).

#### Scenario: Accessibility tab previews live, scales targets and sans font, and reverts on Cancel
- GIVEN an open `ActiveModal::Settings` dialog on the `Accessibility` tab
- WHEN the master toggle is enabled, polarity switches to `A11y Light (AAA)`, and the user either cancels (`Cancel` / `Escape`) or clicks `Save`
- THEN enabling updates the live context immediately to `A11y Dark (AAA)` with `FontFamily::Proportional` `>= 12.0` pt labels and `>= 28×28` pt controls (`4×4` `PALETTE_16` inside `176.0` pt sidebar and `28×28` in `SlimRailTopStrip`), `Cancel`/`Escape` reverts theme and flags cleanly, and `Save` persists them

### Requirement: Static 2px Outer Focus Rings, Reduced Flash, and Color-Blind Safe AccessKit Labels
When `strong_focus_rings` or `reduced_flash` is active, `crust-app` SHALL draw static `2.0`-pt outer focus rings (`palette.spark`, `StrokeKind::Outside`) on focused custom controls (including the current timeline tile, palette swatch, FG/BG stack, pip gauge, and menu triggers/items), set `text_cursor.blink = false`, suppress `history_flash` (including live preview), pair Icon + Shape + Word on status indicators, and expose named AccessKit labels on `PALETTE_16` and FG/BG stack.

#### Scenario: Focus rings, reduced flash, and named AccessKit color labels behave deterministically
- GIVEN `AccessibilityConfig` with `strong_focus_rings` and `reduced_flash` enabled in `PaintApp`
- WHEN custom controls receive keyboard focus, history steps via undo/redo, and AccessKit nodes are inspected
- THEN focused controls (including the current timeline tile) paint a static `2.0`-pt outer `palette.spark` stroke, `text_cursor.blink` is `false`, `history_flash` is suppressed, `PALETTE_16` swatches expose `<Color Name> (#RRGGBB)` labels, the FG/BG stack has an accessible label, and status indicators pair icon, shape, and word

## MODIFIED Requirements

### Requirement: Application Settings Modal and Shortcut
`crust-app` SHALL expose `Settings...` (`Edit -> Settings...` and `Ctrl+,`, ignored behind open modals and text inputs) styled with the active `UiTheme` palette across **Canvas & Defaults**, **History**, **Interface** (`UiTheme` and `WorkspaceLayout` live-preview selectors), **Accessibility** (master WCAG AAA toggle, polarity selector, and granular flags), and **Privacy & Telemetry**, validating numeric fields before saving and closing cleanly on `Cancel`/`Escape`.

#### Scenario: Ctrl+, and Edit menu open Settings and switch sections
- GIVEN `PaintApp` with no modal open
- WHEN `Ctrl+,` is pressed or `Edit -> Settings...` is clicked and the user switches between `Canvas & Defaults`, `History`, `Interface`, `Accessibility`, and `Privacy & Telemetry`
- THEN `ActiveModal::Settings` opens, displays the configured defaults and keyboard shortcuts overview, suppresses canvas shortcuts while open, preserves any deferred document action (`pending_after_save` / `pending_dropped_file`) on open and close (matching `OmniBar`; an unrelated background browser save keeps it open while a deferred continuation takes over on completion), and closes on `Escape` or `Cancel` without modifying active preferences

#### Scenario: Settings validation rejects out-of-range fields and Save applies valid changes
- GIVEN an open `ActiveModal::Settings` dialog
- WHEN invalid dimensions (`0`, `> 16384`, above the 64 MiB startup memory budget, or edited to exceed the renderer texture limit), brush size (`0` or `> 64`), pixel-grid threshold (`< 2.0` or `> 16.0`), or history limit (`0` or `> 512`) are submitted vs valid values
- THEN invalid inputs keep the modal open with an inline error and unchanged preferences, while valid inputs update live state (brush size, pixel-grid toggle/threshold, history capacity, compact chrome / shortcut-hints flags, active theme, active workspace layout, accessibility preferences, and defaults for `New Canvas`), persist preferences, and close the modal; stored default dimensions already above the renderer texture limit do not block saving unrelated settings until they are edited, and any popup left open behind a newly opened modal (color picker, menu) is closed

#### Scenario: Settings modal switches themes and workspace layout live and reverts on Cancel or Escape
- GIVEN an open `ActiveModal::Settings` dialog on the `Interface` tab
- WHEN the user switches between `Dawn × Signalis` / `Nocturne Forge` / `A11y Dark (AAA)` / `A11y Light (AAA)` or `Contextual Sidebar` / `Slim Rail + Top Context Strip` and presses `Escape`, clicks `Cancel`, or clicks `Save`
- THEN the live UI updates immediately during preview, `Escape` or `Cancel` restores the previously saved theme and layout without persisting changes, and `Save` applies and persists both selections

### Requirement: Persistent User Preferences with Graceful Fallback
`crust-app` SHALL serialize `UserPreferences` (canvas defaults, brush size, pixel-grid, history, chrome, `interface.theme` defaulting to `DawnSignalis`, `interface.workspace_layout` defaulting to `ContextualSidebar`, `accessibility` flags defaulting to `false`, and `telemetry_opt_in` defaulting to `false`) to desktop JSON or `wasm32` `localStorage` (`crust.preferences.v1`), falling back gracefully on missing or corrupt data while honoring `CRUST_TELEMETRY` overrides.

#### Scenario: Preferences round-trip through JSON storage and survive corrupt files
- GIVEN a temporary preferences JSON path (desktop) or JSON payload (`wasm32`)
- WHEN customized preferences (including `UiTheme`, `WorkspaceLayout`, and `"accessibility"` flags) are saved and reloaded vs when the file is missing, not a regular file (directory or FIFO), malformed JSON, omits `interface.theme` / `interface.workspace_layout` / `accessibility`, or contains out-of-range or negative values
- THEN valid saved preferences reload identically across sessions, omitted `interface.theme` / `interface.workspace_layout` / `accessibility` default to `DawnSignalis`, `ContextualSidebar`, and `false`, while missing, non-regular, or malformed storage falls back cleanly to `UserPreferences::default()` without blocking startup, out-of-range integer fields (negative or beyond `u64`) clamp to safe bounds, whole-number floats such as `32.0` keep their value, fractional values keep the default, a number the JSON parser rejects (such as `1e400`) makes the whole file malformed, a file swapped for a FIFO after the regular-file check is rejected on the opened handle (without blocking on Linux, except MIPS and SPARC targets), all without panicking, and a non-UTF-8 config root environment value still selects its own preferences file

#### Scenario: Desktop preferences are stored privately
- GIVEN a per-user `crust` configuration directory that already exists with group- or world-writable permissions on Unix
- WHEN preferences are saved to the default platform location
- THEN the preferences file is written atomically with `0600` permissions and its `crust` directory is restricted to `0700`, so other local users cannot replace the stored telemetry consent, while a `crust` directory that is a symbolic link keeps the permissions of its target

#### Scenario: An opt-out that failed to persist is not reverted by a later save
- GIVEN a desktop session whose telemetry opt-out was applied in memory but could not be written to the preferences file
- WHEN a later Settings save that edits only unrelated fields succeeds
- THEN the saved file carries the opt-out instead of the older stored consent, while a session with no unsaved opt-out (including one whose opt-in failed to persist) keeps adopting the latest stored consent written by another instance

#### Scenario: Privacy preference defaults off and honors CRUST_TELEMETRY overrides
- GIVEN `UserPreferences::default()` vs `telemetry_opt_in = true`
- WHEN `telemetry::Config::from_lookup_with_preference` evaluates desktop consent
- THEN default preferences keep telemetry strictly off, explicit `CRUST_TELEMETRY=0` disables telemetry even if `telemetry_opt_in` is `true`, explicit `CRUST_TELEMETRY=1` enables consent even if `telemetry_opt_in` is `false`, and `wasm32` remains strictly zero outbound telemetry
