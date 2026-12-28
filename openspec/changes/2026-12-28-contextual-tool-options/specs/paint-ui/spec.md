## ADDED Requirements

### Requirement: Contextual Tool Options Section
`crust-app` SHALL render `02 // <TOOL>` options for all 9 tools: `Pencil`/`Eraser`/`Line` show a 1:1 stamp preview (`spark` overflow tick), `[-]`/`[+]` 8-block pip gauge (`[1,2,4,8,12,16,32,64]`), `1..=64 px` `DragValue`, and `10×10` pixel-dot cards (`[1,2,4,8,16,32]`); `Rect`/`Ellipse` add an `Outline`/`Filled` toggle; `Text` shows `[8,16,24,32,48,64]` presets and `Text size:`; `Select` shows 6 action tiles; `Fill`/`Eyedropper` show swatch and `#RRGGBB`/`RGB` telemetry.

#### Scenario: Contextual options swap dynamically across all 9 tools
- GIVEN `PaintApp` rendered in either `ContextualSidebar` or `SlimRailTopStrip` mode
- WHEN the user switches through `Pencil`, `Eraser`, `Line`, `Rect`, `Ellipse`, `Text`, `Select`, `Fill`, and `Eyedropper`
- THEN the options header reads `02 // <TOOL>` and exposes only the tool-appropriate stamp preview, pip gauge, pixel-dot cards, `Outline`/`Filled` toggle, `Text` size presets (accessible before and during placement), `Select` 6-action grid (`Cut`/`Crop` enabled only with a selection), or `Fill`/`Eyedropper` color telemetry

#### Scenario: Pixel-dot presets, pip gauge, and stamp preview stay synchronized and DPI-safe
- GIVEN `Tool::Pencil`, `Tool::Eraser`, or `Tool::Line` active at `1.0`, `0.5`, or `0.25` ppp
- WHEN the user clicks `[-]`/`[+]`, clicks or drags the 8-block pip gauge, or selects a `10×10` pixel-dot card (`1`..`32`)
- THEN `style.size` updates immediately, the live 1:1 checkerboard stamp preview reflects the size and active color (showing a `spark` overflow tick when larger than the preview interior), and all bitmap cells stay strictly inside their tile bounds

### Requirement: Clean Color Controls Row with Reset and Hex Readout
`crust-app` SHALL render `03 // COLORS` with an overlapping FG/BG stack (click swaps), color picker, `Swap` icon button, `Reset B/W` icon button (`ActionGlyph::ResetColors` calling `reset_colors()` to set FG `#000000` and BG `#FFFFFF`), a framed `#RRGGBB` hex readout chip (`palette.viewport` fill, `palette.border_subtle` stroke), and the full 16-color `8×2` palette.

#### Scenario: Reset B/W restores black foreground and white background and syncs open text color
- GIVEN modified FG/BG colors and an optional open `Place Text` entry
- WHEN the user clicks `Reset colors` (`Reset B/W`) or calls `PaintAppState::reset_colors()`
- THEN `primary_color` becomes `#000000`, `secondary_color` becomes `#FFFFFF`, the hex readout chip shows `#000000`, and any open `text_entry.color` updates to `#000000` with `texture_dirty = true`

### Requirement: Workspace Layout Preference with Slim Rail and Top Context Strip
`crust-app` SHALL support `WorkspaceLayout::ContextualSidebar` (default, `176.0` pt sidebar) and `WorkspaceLayout::SlimRailTopStrip` (`52.0` pt slim left rail plus scrollable horizontal `tool_options_strip` keeping all 16 palette swatches one-click reachable), persisted in `UserPreferences` (`interface.workspace_layout`) with omitted v1 JSON defaulting to `ContextualSidebar` and live preview in `Settings -> Interface` reverting on `Cancel`/`Escape`.

#### Scenario: Switching workspace layout previews live, reverts on Cancel/Escape, and persists on Save
- GIVEN a v1 preferences JSON without `interface.workspace_layout` and an open `Settings -> Interface` tab
- WHEN preferences load, the user selects `Slim Rail + Top Context Strip`, and either cancels or saves
- THEN omitted JSON defaults to `ContextualSidebar`, switching immediately renders the slim rail and scrollable top context strip (with all 16 palette swatches reachable), `Cancel`/`Escape` restores `ContextualSidebar`, and `Save` persists `SlimRailTopStrip`

## MODIFIED Requirements

### Requirement: Classic Paint Layout and Crisp Pixel Viewport
`crust-app` SHALL present a top menu bar (`File`, `Edit`, `Image`, `View`, `Help`), either a `176.0` pt `ContextualSidebar` (`02 // <TOOL>` options + `03 // COLORS`) or a `52.0` pt slim tool rail with scrollable top context strip (both exposing `PALETTE_16`, FG/BG swatches, swap, reset B/W, hex chip, and RGB picker), bottom status bar, and central scrollable viewport with checkerboard backdrop and nearest-neighbor `0.25x` to `16x` zoom.

#### Scenario: Nearest-neighbor zoom clamping and coordinate mapping
- GIVEN a `PaintAppState` viewport
- WHEN `set_zoom`, `zoom_in`, `zoom_out`, or `canvas_point_from_offset` is called with normal, out-of-range, or non-finite inputs
- THEN zoom clamps cleanly to `[0.25, 16.0]` (resetting non-finite values to `1.0`) and offsets map accurately to canvas pixels

#### Scenario: Status bar and dirty window title indicator
- GIVEN a canvas with an active path or untitled state and optional cursor coordinates
- WHEN `canvas.is_dirty()` transitions from `false` to `true`
- THEN `status_bar_summary()` and `window_title()` reflect cursor `(x, y)`, dimensions, tool, zoom percentage, file name, and a `*` dirty marker

### Requirement: Application Settings Modal and Shortcut
`crust-app` SHALL expose `Settings...` (`Edit -> Settings...` and `Ctrl+,`, ignored behind open modals and text inputs) styled with the active `UiTheme` palette across **Canvas & Defaults**, **History**, **Interface** (including `UiTheme` and `WorkspaceLayout` live-preview selectors), and **Privacy & Telemetry**, validating numeric fields before saving and closing cleanly on `Cancel`/`Escape` without mutating active preferences.

#### Scenario: Ctrl+, and Edit menu open Settings and switch sections
- GIVEN `PaintApp` with no modal open
- WHEN `Ctrl+,` is pressed or `Edit -> Settings...` is clicked and the user switches between `Canvas & Defaults`, `History`, `Interface`, and `Privacy & Telemetry`
- THEN `ActiveModal::Settings` opens, displays the configured defaults and keyboard shortcuts overview, suppresses canvas shortcuts while open, preserves any deferred document action (`pending_after_save` / `pending_dropped_file`) on open and close (matching `OmniBar`; an unrelated background browser save keeps it open while a deferred continuation takes over on completion), and closes on `Escape` or `Cancel` without modifying active preferences

#### Scenario: Settings validation rejects out-of-range fields and Save applies valid changes
- GIVEN an open `ActiveModal::Settings` dialog
- WHEN invalid dimensions (`0`, `> 16384`, above the 64 MiB startup memory budget, or edited to exceed the renderer texture limit), brush size (`0` or `> 64`), pixel-grid threshold (`< 2.0` or `> 16.0`), or history limit (`0` or `> 512`) are submitted vs valid values
- THEN invalid inputs keep the modal open with an inline error and unchanged preferences, while valid inputs update live state (brush size, pixel-grid toggle/threshold, history capacity, compact chrome / shortcut-hints flags, active theme, active workspace layout, and defaults for `New Canvas`), persist preferences, and close the modal; stored default dimensions already above the renderer texture limit do not block saving unrelated settings until they are edited, and any popup left open behind a newly opened modal (color picker, menu) is closed

#### Scenario: Settings modal switches themes and workspace layout live and reverts on Cancel or Escape
- GIVEN an open `ActiveModal::Settings` dialog on the `Interface` tab
- WHEN the user switches between `Dawn × Signalis` / `Nocturne Forge` or `Contextual Sidebar` / `Slim Rail + Top Context Strip` and presses `Escape`, clicks `Cancel`, or clicks `Save`
- THEN the live UI updates immediately during preview, `Escape` or `Cancel` restores the previously saved theme and layout without persisting changes, and `Save` applies and persists both selections

### Requirement: Persistent User Preferences with Graceful Fallback
`crust-app` SHALL serialize `UserPreferences` (canvas defaults, brush size, pixel-grid settings, history limit/timeline/effects, chrome density/hints, `interface.theme` defaulting to `DawnSignalis`, `interface.workspace_layout` defaulting to `ContextualSidebar`, and opt-in telemetry defaulting to `false`) to desktop JSON or `wasm32` `localStorage` (`crust.preferences.v1`), falling back gracefully on missing, unreadable, or corrupt data while honoring `CRUST_TELEMETRY` overrides.

#### Scenario: Preferences round-trip through JSON storage and survive corrupt files
- GIVEN a temporary preferences JSON path (desktop) or JSON payload (`wasm32`)
- WHEN customized preferences (including `UiTheme` and `WorkspaceLayout`) are saved and reloaded vs when the file is missing, not a regular file (directory or FIFO), malformed JSON, omits `interface.theme` / `interface.workspace_layout`, or contains out-of-range or negative values
- THEN valid saved preferences reload identically across sessions, omitted `interface.theme` / `interface.workspace_layout` default to `DawnSignalis` and `ContextualSidebar`, while missing, non-regular, or malformed storage falls back cleanly to `UserPreferences::default()` without blocking startup, out-of-range integer fields (negative or beyond `u64`) clamp to safe bounds, whole-number floats such as `32.0` keep their value, fractional values keep the default, a number the JSON parser rejects (such as `1e400`) makes the whole file malformed, a file swapped for a FIFO after the regular-file check is rejected on the opened handle (without blocking on Linux, except MIPS and SPARC targets), all without panicking, and a non-UTF-8 config root environment value still selects its own preferences file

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
