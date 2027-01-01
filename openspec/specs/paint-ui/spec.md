# Specification: Paint UI

## Purpose

Defines Crust's minimal desktop and browser Paint interface built on pure-Rust `eframe` (`glow`/`x11`/`wayland` on native desktop and `WebRunner` on `wasm32-unknown-unknown`) with headless-testable state in `PaintAppState`.

## Cross-Spec Impact

- `canvas-core` provides `crust_core::version::release_version()`, `format_window_title()`, and `History::set_max_snapshots()` so desktop and WebAssembly titles derive from the canonical version source and Settings history limits apply cleanly to the bounded undo/redo stack.
- `telemetry` (`openspec/specs/telemetry/spec.md`) and `PRIVACY.md` remain authoritative for opt-in telemetry: the Settings privacy preference defaults to `false`, explicit `CRUST_TELEMETRY` environment variables take precedence on desktop, and `wasm32` remains strictly zero outbound telemetry.
- `release-observability` stamps the matching versioned `<title>` in `scripts/build-wasm` and verifies startup `document.title` parity against `/version.json` in `scripts/e2e-wasm-smoke.mjs`.
- `crust-cli`, `crust-api`, and `crust-mcp` keep their existing canonical version contracts (`--version`, `version --json`, `GET /v1/meta`, MCP `initialize` `serverInfo.version`) unchanged.

## Surface Parity

- Desktop/Web GUI: `crust-app` implements Crust's interactive layout, tools, selection, canvas transforms, undo/redo history, zoom, modals (including `Settings...` via `Edit -> Settings...` and `Ctrl+,` with persistent `UserPreferences`), the Omni Bar command palette (`Ctrl+K` / `Ctrl+Shift+P` / `View -> Command Palette...`), the miniature history timeline strip with undo/redo change highlight (`View -> History Timeline`), shortcuts, theme selection (`DawnSignalis` default, `NocturneForge`, `A11yDark`, `A11yLight`), menu hover/open highlights, pixel grid overlay, PNG Open/Save/Save As flows, OS image clipboard Copy/Cut/Paste, versioned window and browser tab titles (`<document>[*] - Crust v<release_version>` via native viewport commands on Desktop and the `web.rs` `set_document_title` adapter plus staged HTML `<title>` on WebAssembly), and the `Help` menu (`About Crust`, `Check for Updates...`, `Auto-Update`, and `Wiki / Documentation`) across native desktop (`x11`/`wayland`) and browser WebAssembly (`wasm32-unknown-unknown` via `eframe::WebRunner`). Desktop uses local filesystem paths (`OpenPath` / `SaveAsPath`), a local user preferences JSON file (`$XDG_CONFIG_HOME/crust/preferences.json` / `~/.config/crust/preferences.json` / `%APPDATA%/crust/preferences.json`), synchronous `ArboardClipboard` / bounded `wl-paste` image clipboard access, and GitHub Release checks on explicit `Check for Updates...` click or when `auto_update` is enabled; WebAssembly transposes Open (`showOpenFilePicker` / `<input type="file" accept="image/png">` fallback + canvas PNG drag-and-drop), Save (`showSaveFilePicker` retained `FileSystemFileHandle` in-place write or `<a download>` Blob fallback), Save As, top-bar clickable Save status indicator, `ConfirmUnsaved`, filename-only title/status display, `beforeunload` dirty guard, persistent preferences via browser `localStorage` (`crust.preferences.v1`) with graceful fallback, and OS image clipboard integration (`paste` events, `navigator.clipboard.read()`, and `navigator.clipboard.write()` with client-side bounded PNG decode/encode and graceful in-app clipboard fallback) without OS path assumptions, executing 100% client-side over HTTPS with zero server storage, zero `wasm32` telemetry/analytics beacons, and strictly same-origin `/version.json` update checks on startup and `300s`-cooldown focus return (plus explicit `Check for Updates...`, preserving `connect-src 'self'` with zero third-party requests) independently of `auto_update` to uphold zero-knowledge document privacy. Remaining desktop-only exception on `wasm32`: `File -> Quit` window closing is omitted.
- CLI/OpenAPI/MCP: document operations (canvas, draw including brush `tip` selection, selection, transform, history, zoom, PNG file Open/Save, and state) alongside version/metadata inspection (`crust-cli --version`, `crust-cli version`, `GET /v1/meta`, `crust_get_meta`, MCP `initialize` `serverInfo.version`) and explicit on-demand update checking (`crust-cli update check --json`, `GET /v1/updates/check`, `crust_check_updates`) are mirrored cleanly by `crust-cli`, `openapi/crust-api.yaml`, and `crust-mcp` (`wasm32` web builds run in the browser without a local TCP server).
- `gui-only:` theme styling, menu hover/open highlights, chrome layout, contextual tool options and brush tip cards, `Reset B/W`, the text overlay window, the interactive `Settings...` modal and local user preferences store, `Help -> Auto-Update`, verified desktop `Update Now`, the non-blocking update popup (`Dismiss` / `Skip this version`), the Omni Bar command palette (a keyboard launcher over commands whose document effects are already mirrored by CLI/OpenAPI/MCP), the miniature history timeline and its change highlight (a visual browser over the same undo/redo states that `history undo` / `history redo` already reach through CLI/OpenAPI/MCP, whose `undo_depth` / `redo_depth` state fields are unchanged), browser `<canvas>` WebAssembly mounting (`start_crust` / `web/index.html`), native window / browser `<title>` rendering, browser picker / download / `beforeunload` UX, and the pixel grid overlay only affect interactive viewport rendering and local UI ergonomics and have no CLI/OpenAPI/MCP counterpart.

## Requirements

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

### Requirement: Interactive Selection Resize Handles and Alpha-Aware Paste
`crust-app` SHALL render 8 corner/edge resize handles on active and floating selections across desktop and `wasm32` (inert behind modals), lifting stationary selections on drag, scaling via `SelectionBuffer::resize_stretch` with `Shift` aspect-ratio lock, moving on interior drag, compositing pasted RGBA patches with transparency via `composite_region`, committing in one undo step, and cancelling on `Escape`.

#### Scenario: Dragging inside selection moves it and dragging resize handles scales with Shift lock
- GIVEN an active or floating selection on desktop or `wasm32`
- WHEN the user drags inside the selection bounds vs drags any of the 8 corner/edge handles (with or without `Shift`)
- THEN dragging inside moves the floating selection without starting a new marquee, dragging a handle previews nearest-neighbor scaling (`Shift` preserves original aspect ratio) with the opposite anchor pinned, `Enter` or clicking outside commits a single undo step, and `Escape` restores the pre-drag canvas

#### Scenario: Pasting RGBA image with transparency composites over underlying canvas
- GIVEN a painted canvas and a pasted RGBA patch containing both transparent (`alpha = 0`) and opaque (`alpha = 255`) pixels
- WHEN the patch is pasted as a floating selection and committed
- THEN transparent pixels preserve the underlying canvas pixels in both the live preview and the committed canvas

### Requirement: Headless-Testable Application State Separation
`crust-app` SHALL isolate tool selection, stroke lifecycle, zoom, color state, modal state, file orchestration, shortcuts, and status formatting inside `PaintAppState`, keeping `eframe::App` rendering glue minimal.

#### Scenario: Default application state initialization
- GIVEN a freshly constructed `PaintAppState::new()`
- WHEN inspected before user edits
- THEN it holds a clean `800x600` white canvas, `Tool::Pencil`, brush size `1`, black foreground, white background, `1.0` zoom, and no active modal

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

### Requirement: Interactive Tool Dispatch and Deferred Shape Previews
`PaintAppState` SHALL apply `Pencil` and `Eraser` strokes immediately with pre-stroke undo snapshots, defer `Line`, `Rect`, and `Ellipse` rasterization through a non-mutating preview until release, and support `Fill` and `Eyedropper` cleanly.

#### Scenario: Shape preview commits only on release
- GIVEN `Tool::Rect` active in `PaintAppState`
- WHEN `begin_stroke` and `continue_stroke` run without `end_stroke`
- THEN `display_rgba()` renders the live rectangle preview while `canvas.is_dirty()` remains `false` and `history.can_undo()` stays `false` until `end_stroke()` commits it

#### Scenario: Cancel stroke discards active shape preview
- GIVEN an active `DragState::Shape` preview
- WHEN `cancel_stroke()` or `set_tool()` is called before release
- THEN the preview is discarded without mutating the canvas or pushing history

#### Scenario: A stroke outside the canvas records nothing
- GIVEN a Pencil or Eraser stroke made with the pointer or through `POST /v1/draw/stroke` (and the CLI / MCP commands that use it), with existing undo history, including on a canvas larger than the history byte budget
- WHEN a stroke starts and stays where its brush cannot touch the canvas, or starts there and later enters the canvas
- THEN a stroke that never reaches the canvas leaves pixels, undo, redo, and the timeline untouched, and one that enters records a single pre-stroke snapshot when it first reaches the canvas, so one undo removes the whole stroke

### Requirement: Built-In Modals and PNG File Lifecycle
`crust-app` SHALL provide built-in modals for `NewCanvas`, `ResizeCanvas` (via `Image -> Resize Canvas...` and `Edit -> Resize...`, offering `Crop / Extend` vs `Stretch (nearest-neighbor)`, optional `Lock aspect ratio`, `1..=16384` per side, and `width * height * 4 <= 64 MiB`), `OpenPath`, and `SaveAsPath` with inline errors, clearing `is_dirty()` on save and resetting history on `New` or `Open`.

#### Scenario: Invalid modal input preserves state and surfaces error
- GIVEN an open `NewCanvas`, `ResizeCanvas`, `OpenPath`, or `SaveAsPath` modal
- WHEN invalid dimensions (including `0`, `> 16384`, or over-budget `width * height * 4 > 64 MiB` such as `4097x4096` or `16384x1025`), empty paths, or unreadable PNG paths are confirmed
- THEN the modal stays open with a descriptive inline `error` and leaves the existing canvas, undo history, and pending edits intact

#### Scenario: Resize modal applies Crop or Stretch with aspect lock and single undo
- GIVEN an open `ResizeCanvas` modal with `Lock aspect ratio` toggled on or off
- WHEN the user edits width or height, selects `Crop / Extend` or `Stretch (nearest-neighbor)`, and confirms new valid dimensions
- THEN aspect lock keeps the paired dimension synchronized on valid input, the chosen mode matches `POST /v1/canvas/resize` semantics, and a single `undo()` restores original dimensions and pixels (same-size confirms remain no-ops)

#### Scenario: Save As, edit, save, and reopen round-trip
- GIVEN a modified canvas with no active path
- WHEN `SaveAsPath` saves to a temporary PNG file, another edit is made, `save()` runs, and `OpenPath` reloads it
- THEN `is_dirty()` clears on each save, `active_path` persists, and reloading restores exact pixels with cleared history

### Requirement: Keyboard Shortcuts with Modal Input Suppression
`PaintAppState` SHALL support undo/redo (`Ctrl+Z`, `Ctrl+Y`, `Ctrl+Shift+Z`), file shortcuts (`Ctrl+N`, `Ctrl+O`, `Ctrl+S`, `Ctrl+Shift+S`), tool keys (`B`, `E`, `G`, `L`, `R`, `O`, `I`), brush sizing (`[`, `]`), zoom (`Ctrl+=`, `Ctrl+-`, `Ctrl+0`), and `Escape`, reliably dispatching `Ctrl+Z`/`Ctrl+Y`/`Ctrl+Shift+Z` across desktop and `wasm32` when no modal or text field captures input, while suppressing non-`Escape` shortcuts behind modals.

#### Scenario: Non-Escape shortcuts ignored during modal input
- GIVEN an open modal in `PaintAppState`
- WHEN `ShortcutCommand::SelectTool` or `ShortcutCommand::Undo` is dispatched
- THEN the shortcut is ignored, whereas `ShortcutCommand::CancelOrCloseModal` closes the modal

#### Scenario: Ctrl+Z and Ctrl+Y / Ctrl+Shift+Z reliably undo and redo after edits including Delete Selection
- GIVEN a canvas on desktop or `wasm32` where an edit (such as `Delete Selection` or a brush/shape commit) was performed and no modal or text-input field is focused
- WHEN `Ctrl+Z` and then `Ctrl+Y` (or `Ctrl+Shift+Z`) are pressed (even when non-text UI controls previously held focus)
- THEN `Ctrl+Z` undoes the edit identically to clicking the Undo button, and `Ctrl+Y` / `Ctrl+Shift+Z` redoes it identically to clicking the Redo button

### Requirement: Rectangular Selection Tool and Floating Move Lifecycle
`PaintAppState` SHALL support `Tool::Select` (`S` shortcut) to define a `SelectionRect`, lift pixels on drag inside the active selection (clearing origin with `secondary_color`), preview the floating move without committing until deselected or confirmed, and restore on `Escape`.

#### Scenario: Select region, drag to move, and commit on deselect
- GIVEN `Tool::Select` active in `PaintAppState`
- WHEN the user drags to select a region, drags from inside that region to a new offset, and clicks outside or presses `Enter`
- THEN the origin is filled with `secondary_color`, the pixels move to the new offset, and a single undoable snapshot restores the pre-move canvas

#### Scenario: Escape cancels floating move and restores origin
- GIVEN an active moved floating selection not yet committed
- WHEN `ShortcutCommand::CancelOrCloseModal` (`Escape`) is dispatched
- THEN the floating selection is canceled and the canvas returns cleanly to its pre-move state

### Requirement: Selection Clipboard Actions and Crop
`crust-app` SHALL expose `Cut` (`Ctrl+X`), `Copy` (`Ctrl+C`), `Paste` (`Ctrl+V`), `Delete` (`Delete`/`Backspace`), and `Crop to Selection` in `Edit` and shortcuts (suppressing them behind modals): `Cut`/`Delete`/`Crop` require an active selection, while `Copy` and `Paste` work with or without a selection.

#### Scenario: Copy and paste floating selection
- GIVEN an active `SelectionRect` on the canvas
- WHEN `Copy` and then `Paste` are triggered
- THEN a floating selection holding the copied pixels appears at `(0, 0)` ready to position and commit, while `Ctrl+X`/`Ctrl+C`/`Ctrl+V`/`Delete`/`S` remain ignored during open modals

#### Scenario: Cut, Delete, and Crop mutate canvas with undo support
- GIVEN an active selection
- WHEN `Cut`, `Delete`, or `CropToSelection` is triggered
- THEN the canvas updates (`Cut` also populates both the in-app and OS clipboards) and `undo()` restores the prior canvas and dimensions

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

### Requirement: Terse Middle-Dot Status Bar and Glyph-With-Word State
`PaintAppState::status_bar_summary` SHALL format factual status segments separated by ` · ` and pair a glyph with a word (`◆ modified` when dirty, `✔ clean` when unmodified) while `window_title()` formats `<document>[*] - Crust v<release_version>` using `crust_core::version`. Both the native desktop viewport title and the WebAssembly browser page `<title>` (`document.title`) SHALL stay synchronized with `window_title()`.

#### Scenario: Clean and dirty status bar and versioned window title formatting
- GIVEN a `PaintAppState` with a clean canvas and after a brush edit or file rename
- WHEN `status_bar_summary()` and `window_title()` are evaluated
- THEN `status_bar_summary()` joins cursor, size, tool, zoom, path, and `✔ clean` (or `◆ modified` when dirty) with ` · `, and `window_title()` returns `<document> - Crust v<release_version>` when clean and `<document>* - Crust v<release_version>` when dirty

#### Scenario: Native desktop initial title and WebAssembly document title stay synchronized
- GIVEN a desktop launch (`native_options()`) or WebAssembly startup (`start_crust`) and subsequent canvas edits or document renames
- WHEN the application initializes and `PaintApp` updates its viewport title
- THEN the initial desktop window title, staged `index.html` `<title>`, and live WebAssembly `document.title` all display `Untitled - Crust v<release_version>` on boot and update immediately when the document name or dirty `*` state changes, matching `crust-cli --version`, `GET /v1/meta`, and `crust-mcp`

### Requirement: Unsaved Changes Confirmation Guard
`crust-app` SHALL protect unsaved canvas edits when triggering `New` (`File -> New...`, `Ctrl+N`), `Open` (`File -> Open...`, `Ctrl+O`), or `Quit` (`File -> Quit` or window close request) while `canvas.is_dirty()` is `true`, opening `ActiveModal::ConfirmUnsaved` with **Save**, **Discard**, and **Cancel** actions.

#### Scenario: Clean canvas bypasses unsaved-changes confirmation
- GIVEN a `PaintAppState` whose `canvas.is_dirty()` is `false`
- WHEN `request_new_canvas()`, `request_open_path()`, or `request_quit()` is invoked
- THEN `ConfirmUnsaved` is not shown and `NewCanvas`, `OpenPath`, or `should_quit = true` takes effect immediately

#### Scenario: Cancel preserves dirty canvas and cancels pending action
- GIVEN a dirty canvas with `ActiveModal::ConfirmUnsaved` open for `NewCanvas`, `OpenPath`, or `Quit`
- WHEN **Cancel** or `Escape` (`CancelOrCloseModal`) is triggered
- THEN the modal closes, `canvas.is_dirty()` remains `true`, `should_quit` stays `false`, and no pending action executes

#### Scenario: Discard executes pending action immediately
- GIVEN a dirty canvas with `ActiveModal::ConfirmUnsaved` open for `NewCanvas`, `OpenPath`, or `Quit`
- WHEN `confirm_unsaved_discard()` is triggered
- THEN the modal clears any pending continuation and immediately opens `NewCanvas`, opens `OpenPath`, or sets `should_quit = true`

#### Scenario: Save with active path writes PNG before continuing
- GIVEN a dirty canvas with `active_path` set to a writable PNG path and `ConfirmUnsaved` open for `NewCanvas`, `OpenPath`, or `Quit`
- WHEN `confirm_unsaved_save()` is triggered
- THEN the canvas saves to `active_path`, clears `is_dirty()`, and executes the pending `NewCanvas`, `OpenPath`, or `Quit` action (or keeps the error visible without executing if saving fails)

#### Scenario: Save on untitled canvas routes through Save As before continuing
- GIVEN a dirty untitled canvas (`active_path` is `None`) with `ConfirmUnsaved` open for `NewCanvas`, `OpenPath`, or `Quit`
- WHEN `confirm_unsaved_save()` is triggered, followed by confirming a valid path in `SaveAsPath`
- THEN the canvas saves to the chosen path and the pending `NewCanvas`, `OpenPath`, or `Quit` action executes automatically (and cancelling `SaveAsPath` clears the pending action)

### Requirement: Image Menu and History-Tracked Image Transformations
`crust-app` SHALL expose `Rotate 90° CW`, `Rotate 90° CCW`, `Rotate 180°`, `Flip Horizontal`, `Flip Vertical`, and `Invert Colors` in an `Image` top-level menu, pushing pre-edit snapshots onto `History` for whole-canvas transforms and transforming the active selection patch (floating on first transform) when a selection is present.

#### Scenario: Whole-canvas rotation updates dimensions and supports Undo/Redo
- GIVEN a `PaintAppState` with a rectangular canvas and no active selection
- WHEN `apply_transform(ImageTransform::Rotate90Cw)` runs and `undo()` then `redo()` are invoked
- THEN canvas dimensions swap on transform, `undo()` restores both original dimensions and pixels, and `redo()` reapplies the rotated canvas

#### Scenario: Active selection transform operates on selection pixels without resizing canvas
- GIVEN an active rectangular selection on a canvas
- WHEN `PaintAppState::apply_transform` runs (e.g. `InvertColors`, `FlipHorizontal`, or `Rotate90Cw`)
- THEN the selection pixels lift into a floating selection transformed in place while canvas dimensions remain unchanged, and committing or cancelling follows standard floating selection history semantics

### Requirement: Shift-Constrained Shape Drags
`PaintAppState` SHALL constrain `Line`, `Rect`, and `Ellipse` drags through `constrain_shape_end` while `Shift` is held, applying the identical endpoint to the live `display_rgba()` preview and the shape committed on release, and refreshing the preview when `Shift` changes mid-drag.

#### Scenario: Shift-held preview and commit are identical
- GIVEN `Tool::Rect`, `Tool::Ellipse`, or `Tool::Line` active with `Shift` held
- WHEN `begin_stroke`, `continue_stroke` to an unconstrained endpoint, and `end_stroke` run
- THEN `display_rgba()` shows the square, circle, or 45-degree line before release and the committed canvas pixels equal that preview

#### Scenario: Shift toggled mid-drag updates the preview
- GIVEN an active shape drag
- WHEN `set_shape_constraint` changes from `false` to `true` or back without pointer movement
- THEN it reports the change, marks the texture dirty, and the preview switches between the free and the constrained shape; drags without `Shift` stay unconstrained

#### Scenario: Viewport drag holding Shift commits a square
- GIVEN the rendered application with `Tool::Rect` selected
- WHEN a primary-button drag runs through `render_ui` with `Modifiers::SHIFT` held
- THEN the committed rectangle has equal width and height

### Requirement: Text Tool Placement Overlay
`crust-app` SHALL expose `Tool::Text` (`T`) opening a `Place Text` overlay on primary click with a multi-line text field (`Shift+Enter` newline), `Font size` (`8..=128` px), `Left`/`Center`/`Right` alignment, and foreground (`Text color:`) and outline (`0..=8` px, `Outline color:`) controls, showing a draggable, non-mutating live preview.

#### Scenario: T shortcut and canvas click open the overlay
- GIVEN the rendered application with no modal open
- WHEN `T` is pressed and the canvas receives a primary click
- THEN `Tool::Text` is active, the `Place Text` overlay shows a focused multi-line `Text:` field, `Font size:`, alignment, `Text color:`, outline width, and `Outline color:` controls, and the canvas stays clean

#### Scenario: Typing updates the live preview only
- GIVEN an open text entry at `origin` with its current `TextStyle`
- WHEN text is typed or the font size changes
- THEN `display_rgba()` equals `copy_rgba_with_text_preview_styled` at `origin` using the draft's current `TextStyle` (matching `draw_text(origin, text, primary_color, font_size)` when at default style) while `canvas.is_dirty()` and `history.can_undo()` stay unchanged

#### Scenario: Style controls and preview drag update the live preview only
- GIVEN an open text entry at `origin`
- WHEN multi-line text (`Shift+Enter`) is typed, alignment or foreground/outline style changes, or the user drags inside the live preview bounds on the canvas
- THEN `display_rgba()` equals `copy_rgba_with_text_preview_styled` at the updated `origin` and `TextStyle`, while `canvas.is_dirty()` and `history.can_undo()` stay unchanged

### Requirement: Text Commit and Cancel Lifecycle
`PaintAppState` SHALL commit a text entry on `Enter` (without `Shift`), `Place`, switching tools, saving, or clicking outside the preview with the Text tool, rasterizing it with `draw_text_styled` and pushing one `History` snapshot only when pixels change; `Escape`, `Cancel`, undo, redo, and canvas-replacing actions SHALL discard it cleanly.

#### Scenario: Confirm rasterizes text as one undoable snapshot
- GIVEN an open text entry containing visible multi-line or outlined text
- WHEN `Enter` (without `Shift`) or `Place` confirms it
- THEN the canvas pixels equal the preview, `history.undo_len()` grows by exactly one, and a single `undo()` restores the pre-text canvas

#### Scenario: Escape cancels placement without mutating the canvas
- GIVEN an open text entry containing text (including after dragging the preview)
- WHEN `Escape` (`CancelOrCloseModal`) or `Cancel` is triggered
- THEN the entry closes, any `MoveText` drag clears, canvas pixels and `is_dirty()` are unchanged, and no history snapshot is pushed

#### Scenario: Empty text confirms as a no-op
- GIVEN an open text entry that is empty or whitespace-only
- WHEN it is confirmed
- THEN the entry closes without pushing history or dirtying the canvas

### Requirement: Unified Document Replacement Lifecycle
`PaintAppState::replace_document` SHALL own replacing the active canvas for New Canvas, Open (path/bytes), and HTTP `canvas/new`/`canvas/open`, bumping `document_generation`, clearing `history`, `startup_canvas_pending_limit_check`, `pending_after_save`, `pending_dropped_file`, `modal`, and transients (`drag`, `resize_drag`, `selection_resize_drag`, `selection`, `text_entry`, `history_flash`), marking `texture_dirty`, and queueing `WebFileIntent::ClearRetainedHandle`.

#### Scenario: Document replacement discards active resize and selection drags
- GIVEN a canvas with active `resize_drag`, `selection_resize_drag`, `drag`, `selection`, `text_entry`, `history_flash`, `startup_canvas_pending_limit_check`, `pending_after_save`, `pending_dropped_file`, undo history, and an open modal across Desktop GUI, `wasm32`, or the loopback HTTP bridge (CLI has no interactive state)
- WHEN New Canvas, Open from path, Open from bytes, HTTP `canvas/new`, or HTTP `canvas/open` succeeds
- THEN `document_generation` increments once, every transient interaction and deferred continuation is cleared, `texture_dirty` is `true`, `WebFileIntent::ClearRetainedHandle` is queued, status matches the action, and subsequent `commit_canvas_resize` / `commit_selection_resize` calls are no-ops

### Requirement: Top Bar Clickable Save Status Indicator
`crust-app` SHALL render a clickable saved/unsaved pixel icon immediately right of the truncated document title (`Save (unsaved)` when dirty, `Saved` when clean) that invokes `save()` when no modal is open, while newly opened modals ignore `Enter` on their opening frame.

#### Scenario: Save icon reflects dirty state, saves on click, and stays inert behind modals
- GIVEN `PaintApp` rendered cleanly and then dirtied by a canvas edit
- WHEN the top bar renders and the user clicks the status icon (`Saved` / `Save (unsaved)`)
- THEN clean state displays `Saved` (`STATUS_LIVE`), dirty state displays `Save (unsaved)` (`STATUS_WAITING`), clicking triggers `save()` (writing directly when `active_path` exists or opening `Save PNG As`), and clicks remain inert when a modal is open

#### Scenario: Keyboard Enter on focused save icon keeps Save As open
- GIVEN an untitled canvas with keyboard focus on the `Saved` button
- WHEN `Enter` is pressed once to activate the button
- THEN `Save PNG As` opens and remains open on screen without confirming `untitled.png` on the same frame

### Requirement: Bottom Canvas Bar Undo and Redo Controls
`crust-app` SHALL render `Quick Undo` and `Quick Redo` pixel-icon buttons in the bottom bar below the canvas (ordered left-to-right as Undo then Redo), disabling them when history cannot undo/redo or when any modal is open, while zoom quick controls remain in the top bar.

#### Scenario: Undo and Redo controls sit below the canvas and respect history and modal guards
- GIVEN `PaintApp` rendered with a clean canvas and then edited
- WHEN the user inspects the chrome layout and clicks `Quick Undo`, `Quick Redo`, or `Quick Undo` behind an open modal
- THEN `Quick Undo` and `Quick Redo` align with the bottom status bar below the canvas (`Quick Undo` left of `Quick Redo`), zoom controls stay in the top bar, clicking `Quick Undo`/`Quick Redo` steps history, and clicks stay inert while a modal is open

### Requirement: System Clipboard Image Copy and Paste
`crust-app` SHALL synchronize image `Copy` (`Ctrl+C`), `Cut` (`Ctrl+X`), and `Paste` (`Ctrl+V`) with the OS system clipboard alongside the in-app clipboard, copying the whole canvas when no selection is active and auto-expanding the canvas (with `secondary_color` fill and undo/cancel support) when a pasted image exceeds canvas bounds.

#### Scenario: Copy writes selection or whole canvas to system clipboard
- GIVEN a canvas with either an active `SelectionRect` or no active selection
- WHEN `Copy` (`Ctrl+C` or `Edit -> Copy (Ctrl+C)`) is triggered
- THEN the active selection pixels—or the full canvas pixels when no selection is active—are stored in both the in-app buffer and the OS image clipboard

#### Scenario: Paste from system clipboard auto-expands canvas with undo and cancel
- GIVEN an external image in the OS clipboard whose width or height exceeds the current canvas
- WHEN `Paste` (`Ctrl+V` or `Edit -> Paste (Ctrl+V)`) is triggered
- THEN the canvas expands to fit (filled with `secondary_color`) with the image placed as a floating selection at `(0, 0)`, pressing `Escape` before commit restores original canvas dimensions and pixels, and committing followed by `Undo` restores original dimensions and pixels in a single step

#### Scenario: Paste falls back cleanly when system clipboard has no image
- GIVEN an empty or unavailable OS image clipboard
- WHEN `Paste` is triggered
- THEN `crust-app` falls back to the in-app clipboard if present, or leaves the canvas unmodified with a non-failing status message

### Requirement: Pixel Grid Toggle and Shortcut
`PaintAppState` SHALL hold `show_pixel_grid` (default `false`), toggled by `Ctrl+G` and `View -> Pixel Grid (Ctrl+G)`. `Ctrl+G` MUST be ignored behind modals or text focus; plain `G` selects `Fill`. Status MUST show `Pixel grid on` at/above `pixel_grid_min_zoom`, `Pixel grid on (zoom to <pct>%+ to show)` below (`Grid: <pct>%+` if narrow), rounded up and refreshed on zoom/threshold changes, and `Pixel grid off` when off. Below threshold, the menu SHALL tooltip cutoff and zoom.

#### Scenario: Ctrl+G and the View menu toggle the grid
- GIVEN a default application with `show_pixel_grid` set to `false` at zoom `4.0` (`400%`)
- WHEN `Ctrl+G` is pressed and then `View -> Pixel Grid (Ctrl+G)` is clicked
- THEN `show_pixel_grid` becomes `true` with status `Pixel grid on`, then `false` with status `Pixel grid off`

#### Scenario: Enabling the grid below threshold reports the required zoom
- GIVEN a default application with `show_pixel_grid` set to `false` at zoom `1.0` (`100%`) and `pixel_grid_min_zoom` set to `4.0`
- WHEN `toggle_pixel_grid` is called
- THEN `show_pixel_grid` becomes `true`, `pixel_grid_visible()` is `false`, status reads `Pixel grid on (zoom to 400%+ to show)`, and hovering `View -> Pixel Grid` shows a tooltip naming the `400%+` threshold and current `100%` zoom

#### Scenario: Ctrl+G is ignored while a modal is open
- GIVEN an open modal dialog
- WHEN `Ctrl+G` is pressed
- THEN `show_pixel_grid` is unchanged and the modal stays open

### Requirement: Pixel Grid Zoom Threshold and Crisp Rendering
`crust-app` SHALL draw the pixel grid only when `pixel_grid_visible()` holds (`show_pixel_grid` and `zoom >= preferences.pixel_grid_min_zoom`, default `4.0`, range `2.0..=16.0`), as unfeathered 1-physical-pixel `egui::Shape::Mesh` quads snapped to physical pixel boundaries inside the visible viewport, above the canvas and below the selection outline, with `>= 3.0:1` WCAG non-text contrast over white and black pixels across all themes.

#### Scenario: Grid visibility follows the default 400 percent and custom thresholds
- GIVEN `show_pixel_grid` set to `true`
- WHEN zoom is evaluated against the default `4.0` threshold (`2.0`, just below `4.0`, `4.0`, `8.0`, `16.0`) vs a custom `2.0` threshold configured in Settings
- THEN `pixel_grid_visible()` is `false` below the active threshold and `true` at or above it (`2.0` becomes visible when configured to `2.0`), and is always `false` while `show_pixel_grid` is `false`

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

### Requirement: Menu Bar and Dropdown Item Hover Highlight
`crust-app` SHALL highlight hovered menu bar headers and dropdown menu items with the active palette's `surface_hover` (distinct from `ground` and `panel`), an `accent_lavender` hover stroke, and `text` foreground, and render active `widgets.open` headers with `surface_hover` weak fill and `accent_lavender` border while keeping resting triggers borderless.

#### Scenario: Hovered and open menu widgets visibly contrast with menu bar and dropdown surfaces
- GIVEN `visuals_for(theme)` applied to the `crust-app` `egui::Context` for either `UiTheme::DawnSignalis` or `UiTheme::NocturneForge`
- WHEN inspecting `widgets.hovered` and `widgets.open` alongside `palette.ground` and `palette.panel`
- THEN `palette.surface_hover` differs from both `ground` and `panel`, `widgets.hovered.weak_bg_fill` and `widgets.hovered.bg_fill` equal `surface_hover` with `accent_lavender` stroke and `text` foreground, and `widgets.open` uses `surface_hover` weak fill and `accent_lavender` stroke

### Requirement: WebAssembly Browser Entry Point
`crust-app` SHALL compile its library target (`cdylib` + `rlib`) cleanly for `wasm32-unknown-unknown` by gating native-only clipboard, telemetry, timing, and TCP dependencies behind `#[cfg(not(target_arch = "wasm32"))]`, and MUST export `start_crust` via `wasm-bindgen` paired with `web/index.html` (referencing `/favicon.ico` staged in `wasm-dist`) mounting `PaintApp` onto `<canvas id="crust-canvas">`.

#### Scenario: WebAssembly library and bindgen bundle build cleanly
- GIVEN the `wasm32-unknown-unknown` target and `wasm-bindgen` installed in the devcontainer
- WHEN `scripts/build-wasm` compiles `crust-app --lib` and runs `wasm-bindgen --target web`
- THEN it outputs non-empty `index.html`, `favicon.ico`, `crust_app.js`, and `crust_app_bg.wasm` files with zero warnings under `-D warnings`

#### Scenario: Browser runner mounts PaintApp onto canvas element
- GIVEN `web/index.html` containing `<canvas id="crust-canvas">`
- WHEN `start_crust("crust-canvas")` runs inside a WebAssembly-capable browser
- THEN `eframe::WebRunner` locates the canvas element and mounts `PaintApp` without requiring OS filesystem or native OS clipboard APIs

#### Scenario: WebAssembly bundle serves favicon without 404 console errors
- GIVEN the staged `wasm-dist` bundle built by `scripts/build-wasm`
- WHEN `index.html` is inspected and `/favicon.ico` is requested
- THEN `index.html` includes `<link rel="icon"` pointing to `/favicon.ico` and `favicon.ico` is served with non-empty `.ico` bytes

### Requirement: WebAssembly Browser File Open, Save, and Drag-and-Drop
`crust-app` on `wasm32` SHALL support PNG Open (`Ctrl+O` / `File -> Open`), PNG canvas drag-and-drop, Save (`Ctrl+S` / `File -> Save` / Save icon), and Save As (`Ctrl+Shift+S`) via browser pickers/downloads (`showOpenFilePicker`/`<input type="file">`, retained-handle `showSaveFilePicker` with automatic `<a download>` Blob fallback on unavailability or non-`AbortError` failure), preserving `ConfirmUnsaved`, filename-only display, `Canvas::from_png_bytes`, and `beforeunload` dirty guarding.

#### Scenario: Browser Open and drag-and-drop decode PNG bytes identically to desktop
- GIVEN an encoded PNG selected via browser file picker or dropped onto the canvas viewport
- WHEN valid or invalid PNG bytes arrive in `PaintAppState`
- THEN valid bytes decode via `Canvas::from_png_bytes`, clear history and dirty state, and display the basename filename, while invalid PNG bytes preserve the existing canvas and surface the decode error message without leaking OS paths

#### Scenario: Browser Save retains handle on File System Access and falls back to filename-normalized download
- GIVEN a canvas edited on `wasm32`
- WHEN `Save` or `Save As` runs with File System Access support vs download fallback
- THEN File System Access retains the chosen handle so subsequent `Save` writes in place and `Save As` opens a new picker, while download fallback normalizes `.png` filenames (prompting only when untitled on Save or on Save As), clears dirty state via `finish_external_save`, preserves `ConfirmUnsaved` (`Save` / `Discard` / `Cancel`) deferred continuation, and arms `beforeunload` only while `canvas.is_dirty()` is true

#### Scenario: Browser Save falls back to download when showSaveFilePicker fails
- GIVEN a modified canvas on `wasm32` where `showSaveFilePicker` is unavailable or rejects with a non-`AbortError` error (such as `InvalidStateError` or `"File picker already active"`) vs an explicit user `AbortError`
- WHEN `Save` or `Save As` runs
- THEN non-`AbortError` failures automatically trigger an `<a download>` PNG Blob download and clear `is_dirty()` via `finish_external_save` with clean status feedback, whereas `AbortError` cancels without downloading or clearing `is_dirty()`

### Requirement: Help Menu, About Dialog, On-Demand Update Check, and Wiki Link
`crust-app` SHALL expose a `Help` menu (`About Crust`, `Check for Updates...`, `Auto-Update`, `Wiki / Documentation`) with build metadata and clickable links (`Repository`, `Releases`, `Wiki`). Desktop checks `releases/latest` only on click or when `auto_update` is enabled; `wasm32` checks same-origin `/version.json` on startup, `300s` focus return, and click regardless of `auto_update` (zero third-party calls).

#### Scenario: Help About dialog displays metadata and opens external documentation links
- GIVEN `crust-app` on desktop or `wasm32`
- WHEN the user opens `Help -> About Crust`
- THEN `ActiveModal::About` displays running version (`CRUST_RELEASE_TAG` or `CARGO_PKG_VERSION`), target OS/arch metadata, `MIT` license, and clickable `Wiki`, `Releases`, and `Repository` links (`https://github.com/LesserLasagna/Crust/wiki`) launching via the desktop OS opener or browser tab, preserving unplaced text drafts and any deferred document action (`pending_after_save` / `pending_dropped_file`) on open and close without clobbering open document modals (an unrelated background browser save keeps it open, while a deferred continuation takes over on completion)

#### Scenario: Help Wiki action opens the repository Wiki without leaving the canvas
- GIVEN `crust-app` with no blocking modal open
- WHEN the user selects `Help -> Wiki / Documentation`
- THEN `crust-app` opens `https://github.com/LesserLasagna/Crust/wiki` in a new browser tab without mutating canvas pixels or history

#### Scenario: Desktop update check with auto_update disabled makes zero startup calls
- GIVEN `PaintApp` constructed cleanly on desktop with `auto_update == false` (default)
- WHEN startup completes vs `Help -> Check for Updates...` receives a `releases/latest` JSON payload or transport error
- THEN zero network connections occur on startup, `Checking` transitions non-blockingly into `UpToDate`, `UpdateAvailable` (matching SemVer `major.minor.patch[-prerelease]`), or `Error` (never blocking canvas editing on cancel/close), and untrusted `html_url` values fall back to the canonical repository releases URL

#### Scenario: WebAssembly update check uses strictly same-origin version.json
- GIVEN `crust-app` compiled for `wasm32-unknown-unknown`
- WHEN the user selects `Help -> Check for Updates...`
- THEN only a same-origin `/version.json` request (`mode: "same-origin"`, `redirect: "error"`, `connect-src 'self'`, zero third-party requests) is issued, preserving any deferred document action (`pending_after_save` / `pending_dropped_file`) on open and close, and transitioning to `UpdateAvailable` (`Reload to Update`), `UpToDate`, or `WebManaged`

### Requirement: Interactive Canvas Resize Handles and Preview
`crust-app` SHALL render right, bottom, and bottom-right resize handles outside the canvas border (inert behind modals) with directional cursors, a non-mutating dashed outline preview, and live `WxH → PWxPH` status-bar dimensions while dragging, clamping to `1..=16384`. Releasing commits a single undoable `Crop / Extend` resize within `width * height * 4 <= 64 MiB` (ignoring no-ops and rejecting over-budget sizes); `Escape` cancels cleanly.

#### Scenario: Dragging edge or corner handle previews dimensions without mutating canvas
- GIVEN a canvas with no modal open and a pointer drag starting on the right, bottom, or bottom-right resize handle
- WHEN the pointer moves to a new target coordinate (including beyond canvas bounds or below `1`)
- THEN `Right` updates only width, `Bottom` updates only height, `BottomRight` updates both clamped to `1..=16384`, `status_bar_summary()` shows `WxH → PWxPH`, a dashed outline previews the target bounds, and `canvas`, `is_dirty()`, and `history` stay unchanged

#### Scenario: Releasing resize handle commits once, rejects over-budget, or ignores no-op
- GIVEN an active interactive canvas resize drag
- WHEN the pointer releases at changed in-budget dimensions, over-budget dimensions (`width * height * 4 > 64 MiB`, such as `4097x4096` or `16384x1025`), or unchanged dimensions
- THEN in-budget changed dimensions commit one `Crop / Extend` resize (filling exposed area with `secondary_color`) with a single undo/redo snapshot, over-budget dimensions fail with a status error leaving canvas, undo history, and pending edits untouched, and unchanged dimensions close the drag as a no-op

#### Scenario: Escape cancels active resize drag cleanly
- GIVEN an active interactive canvas resize drag
- WHEN `Escape` (`ShortcutCommand::CancelOrCloseModal`) is dispatched
- THEN the resize drag cancels, the preview clears, and canvas dimensions, pixels, selection, dirty state, and history remain unchanged

### Requirement: WebAssembly Browser Clipboard Image Copy and Paste
`crust-app` on `wasm32` SHALL bridge `Copy` (`Ctrl+C`), `Cut` (`Ctrl+X`), and `Paste` (`Ctrl+V`, `Edit -> Paste`, and Omni Bar `Edit: Paste`) to the browser OS clipboard via `paste` events, `navigator.clipboard.read()`, and `navigator.clipboard.write()` (`image/png`) without suppression by prior `paste` deduplication flags, decoding within `16384x16384`, `32 MiB` PNG, and `64 MiB` RGBA8 bounds with in-app fallback, undo/cancel parity, modal/text suppression, and zero network calls.

#### Scenario: Browser paste event and clipboard read place decoded image as floating selection
- GIVEN a `wasm32` canvas with no modal or text input focused
- WHEN a `paste` event delivers a supported image item (`image/png`, `image/jpeg`, `image/webp`, `image/gif`, or `image/bmp`) or `Ctrl+V` / `Edit -> Paste` / Omni Bar `Edit: Paste` reads one via `navigator.clipboard.read()` (transcoding supported non-PNG blobs to PNG client-side after header dimension preflight, prioritizing `image/png` and then supported formats over unsupported ones)
- THEN `decode_bounded_clipboard_png` enforces `1..=16384`, `32 MiB` PNG, and `64 MiB` RGBA8 limits, places the image as a floating selection at `(0, 0)` (auto-expanding with `secondary_color` if larger), `Escape` restores the pre-paste canvas, and committing supports a single undo step, while unsupported image formats are rejected without mutating the canvas

#### Scenario: Browser copy and cut write PNG blob with graceful in-app fallback
- GIVEN an active selection or whole canvas on `wasm32`
- WHEN `Copy` or `Cut` runs with `navigator.clipboard.write()` permitted vs denied or unavailable
- THEN the in-app clipboard updates immediately and `WebClipboardIntent::WritePng` writes `image/png` via `ClipboardItem`, while permission denial or unavailability preserves the in-app buffer (`ClipboardSync::LocalOnly`) with a non-failing status message

#### Scenario: Browser paste suppresses modal/text conflicts and falls back cleanly
- GIVEN an open modal, focused text input, empty/denied browser clipboard, or oversized/invalid image payload (including after a prior browser `paste` event flag)
- WHEN a browser `paste` event or `Ctrl+V` / `Edit -> Paste` / Omni Bar `Edit: Paste` executes
- THEN browser image paste is ignored while a modal or text input is active (preserving text paste), empty or denied reads fall back to the in-app clipboard (`"Pasted selection"` status, single `"Paste"` undo step on commit) or report a non-failing status, invalid or oversized payloads leave the canvas intact with an error status, and zero outbound network requests occur

### Requirement: Application Settings Modal and Shortcut
`crust-app` SHALL expose `Settings...` (`Edit -> Settings...` and `Ctrl+,` / `ShortcutCommand::OpenSettings`, ignored behind modals and text inputs) styled with the active `UiTheme` across **Canvas & Defaults**, **History**, **Interface** (`UiTheme`/`WorkspaceLayout` live preview), **Accessibility** (WCAG AAA controls), and **Privacy & Telemetry** (shared `auto_update` toggle), validating numeric fields before saving and closing cleanly on `Cancel`/`Escape`.

#### Scenario: Ctrl+, and Edit menu open Settings and switch sections
- GIVEN `PaintApp` with no modal open
- WHEN `Ctrl+,` is pressed or `Edit -> Settings...` is clicked and the user switches between `Canvas & Defaults`, `History`, `Interface`, `Accessibility`, and `Privacy & Telemetry`
- THEN `ActiveModal::Settings` opens, displays the configured defaults and keyboard shortcuts overview, suppresses canvas shortcuts while open, preserves any deferred document action (`pending_after_save` / `pending_dropped_file`) on open and close (matching `OmniBar`; an unrelated background browser save keeps it open while a deferred continuation takes over on completion), and closes on `Escape` or `Cancel` without modifying active preferences

#### Scenario: Settings validation rejects out-of-range fields and Save applies valid changes
- GIVEN an open `ActiveModal::Settings` dialog
- WHEN invalid dimensions (`0`, `> 16384`, above the 64 MiB startup memory budget, or edited to exceed the renderer texture limit), brush size (`0` or `> 64`), pixel-grid threshold (`< 2.0` or `> 16.0`), or history limit (`0` or `> 512`) are submitted vs valid values
- THEN invalid inputs keep the modal open with an inline error and unchanged preferences, while valid inputs update live state (brush size, pixel-grid toggle/threshold, history capacity, compact chrome / shortcut-hints flags, active theme, active workspace layout, accessibility preferences, `auto_update`, and defaults for `New Canvas`), persist preferences, and close the modal; stored default dimensions already above the renderer texture limit do not block saving unrelated settings until they are edited, and any popup left open behind a newly opened modal (color picker, menu) is closed

#### Scenario: Settings modal switches themes and workspace layout live and reverts on Cancel or Escape
- GIVEN an open `ActiveModal::Settings` dialog on the `Interface` tab
- WHEN the user switches between `Dawn × Signalis` / `Nocturne Forge` / `A11y Dark (AAA)` / `A11y Light (AAA)` or `Contextual Sidebar` / `Slim Rail + Top Context Strip` and presses `Escape`, clicks `Cancel`, or clicks `Save`
- THEN the live UI updates immediately during preview, `Escape` or `Cancel` restores the previously saved theme and layout without persisting changes, and `Save` applies and persists both selections

#### Scenario: Settings Privacy update notification toggle shares auto_update state
- GIVEN an open `Settings -> Privacy & Telemetry` tab
- WHEN the user toggles `"Notify when a new version is available"` and clicks `Save` vs `Cancel` (or another instance changed `auto_update` or `telemetry_opt_in` while the draft edited unrelated fields)
- THEN `Save` persists `UserPreferences.auto_update` as the single source of truth shared with `Help -> Auto-Update`, `Cancel` discards the edit, unrelated saves preserve concurrent `auto_update`, `skipped_update_version`, and revoked `telemetry_opt_in`, and privacy copy clarifies that desktop checks GitHub Releases only when opted in or on explicit `Check for Updates...` while `wasm32` checks same-origin `/version.json` only

### Requirement: Persistent User Preferences with Graceful Fallback
`crust-app` SHALL serialize `UserPreferences` (canvas/brush/grid/history/timeline/effects/chrome, `interface.theme`, `interface.workspace_layout`, `accessibility` flags, `telemetry_opt_in`, and `auto_update` defaulting to `false`, plus optional sanitized `skipped_update_version`) to desktop JSON or `wasm32` `localStorage` (`crust.preferences.v1`), falling back gracefully on missing, unreadable, or corrupt data and honoring `CRUST_TELEMETRY` overrides.

#### Scenario: Preferences round-trip through JSON storage and survive corrupt files
- GIVEN a temporary preferences JSON path (desktop) or JSON payload (`wasm32`)
- WHEN customized preferences (including `UiTheme`, `WorkspaceLayout`, and `"accessibility"` flags) are saved and reloaded vs when the file is missing, not a regular file (directory or FIFO), malformed JSON, omits `interface.theme` / `interface.workspace_layout` / `accessibility`, or contains out-of-range or negative values
- THEN valid saved preferences reload identically across sessions, omitted `interface.theme` / `interface.workspace_layout` / `accessibility` default to `DawnSignalis`, `ContextualSidebar`, and `false`, while missing, non-regular, or malformed storage falls back cleanly to `UserPreferences::default()` without blocking startup, out-of-range integer fields (negative or beyond `u64`) clamp to safe bounds, whole-number floats such as `32.0` keep their value, fractional values keep the default, a number the JSON parser rejects (such as `1e400`) makes the whole file malformed, a file swapped for a FIFO after the regular-file check is rejected on the opened handle (without blocking on Linux, except MIPS and SPARC targets), all without panicking, and a non-UTF-8 config root environment value still selects its own preferences file

#### Scenario: Skipped update version omits when None and sanitizes invalid values
- GIVEN `UserPreferences` with `skipped_update_version` set to `None`, `"  v0.2.0  "`, a control-character string, an oversized string (`> 64` chars), or a non-string JSON value
- WHEN serialized with `to_json_string()` and reloaded with `from_json_str()`
- THEN `None` omits `"skipped_update_version"` from `"updates"` for backwards-compatible v1 JSON, `"  v0.2.0  "` trims and round-trips cleanly, and empty, control-character, oversized, or non-string values sanitize to `None`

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

### Requirement: Single Command Table
`crust-app` SHALL define the name, menu name, and triggering chords of every Omni Bar command once, in one table, deriving all shortcut hint strings (including the Omni Bar launcher and extra shortcuts), tool panel order, keyboard dispatch, menu item text, Settings shortcut overview, and Omni Bar rows from those chords on desktop and `wasm32`. Global chords use the same ordered event scan with each event's own modifiers, and `Alt` chords never trigger `Ctrl` or single-key shortcuts.

#### Scenario: Menus, shortcuts, the Settings overview, and the Omni Bar agree
- GIVEN the command table entry `Save As...` with chord `Ctrl+Shift+S` and the Omni Bar launcher chords `Ctrl+K` / `Ctrl+Shift+P`
- WHEN each surface is inspected separately, and `Ctrl+Shift+S` is pressed with no modal open
- THEN every shortcut hint string is derived from chord data without duplication, the menu item reads `Save As... (Ctrl+Shift+S)`, the overview and the Omni Bar row show `Ctrl+Shift+S` beside `Save As...`, and the key press, the menu item, and the Omni Bar row run the same Save As path

#### Scenario: Presses batched into one frame run the earliest one
- GIVEN no modal and no focused text field, with `Ctrl` held
- WHEN `Z` and then `S` (or `Z` and then `G`, or `G` before `Ctrl` is pressed) are sent within one frame
- THEN only the earliest chord in event order runs (`Undo`, `Undo`, or `Fill` respectively), each press is matched with the modifiers held when it was typed, global chords follow the same ordered scan, `Ctrl+Alt+<key>` and `Alt+<key>` trigger nothing, and while a `Place Text` draft is being edited only the Save and Save As keys of the table reach the canvas

#### Scenario: A Shift-specific chord wins and single keys need no modifier
- GIVEN no modal and no focused text field
- WHEN `Ctrl+Shift+Z`, `Ctrl+Z`, `Ctrl+G`, `Ctrl+Shift+K`, `Ctrl+P`, and `G` are pressed in turn
- THEN they run Redo, Undo, Toggle Pixel Grid, nothing, nothing, and select the Fill tool respectively, and a single-key command never runs while `Ctrl` is held

### Requirement: Miniature History Timeline
`crust-app` SHALL render a compact history timeline strip above the status bar on desktop and `wasm32` (default on; toggled via `View -> History Timeline`, Omni Bar, `Settings -> History`, a strip `Collapse History Timeline` button outside horizontal scrolling, and a status bar `Toggle History Timeline` chip beside `Quick Redo`), showing labelled thumbnail tiles for retained states near the cursor and jumping through the `Ctrl+Z` / `Ctrl+Y` path.

#### Scenario: Timeline lists labelled states and tracks the cursor
- GIVEN a document with several edits made through different tools and one undo
- WHEN the timeline strip is visible
- THEN it shows one tile per retained state in order (the earliest as `Start`, later ones named after their action such as `Pencil`, `Fill`, or `Clear Canvas`), marks the cursor tile as current, dims the redoable tiles after it, limits itself to the states nearest the cursor when history is long, scrolls the current tile into view when the cursor moves, draws the current tile from committed pixels (no text draft, shape preview, or floating selection), names a cut `Cut`, and disappears when hidden from the View menu, Settings, the strip collapse button, or the status bar toggle

#### Scenario: Direct collapse and status bar toggle show and hide the timeline
- GIVEN `PaintApp` rendered with the history timeline visible
- WHEN the user clicks `Collapse History Timeline` on the strip (even when history overflows horizontally), then clicks `Toggle History Timeline` (`Timeline ▴`) in the bottom-right status bar to re-expand, clicks `Toggle History Timeline` (`Timeline ▾`) again to hide, or clicks either control while a modal or the Omni Bar is open
- THEN the strip collapse button stays visible outside horizontal scrolling, collapsing hides the strip and drops cached thumbnail textures, both controls stay synchronized with `View -> History Timeline` and the Omni Bar, clicks stay inert while a modal or the Omni Bar is open, and `Toggle History Timeline` sits to the right of `Quick Redo` without overlapping status text at `640px` width

#### Scenario: Clicking a tile jumps to that state
- GIVEN a visible timeline with undo and redo states and no modal open
- WHEN an earlier or later tile is clicked
- THEN the canvas, cursor, and Undo/Redo availability match that state exactly as the equivalent number of `Ctrl+Z` / `Ctrl+Y` presses would, open text drafts and drag previews are discarded like undo does, tiles are disabled while any modal or the Omni Bar is open, the restored pixels are shown on the same frame, and a jump whose target was evicted on the way reports the state it stopped at instead of success

#### Scenario: The current tile waits for the end of a stroke
- GIVEN a visible timeline and a stroke or drag in progress
- WHEN the pointer keeps moving and is then released
- THEN the current tile keeps its previous thumbnail while the stroke is in progress and shows the committed pixels once it ends

### Requirement: Undo and Redo Change Highlight
`crust-app` SHALL briefly outline the canvas region that changed whenever `Ctrl+Z`, `Ctrl+Y`, the Undo/Redo controls, or a timeline jump moves through history, fading the highlight out within half a second without modifying canvas pixels, saved PNG files, or history, and SHALL skip it when the `Settings -> History` transition-effects preference is off.

#### Scenario: Stepping through history highlights the changed region
- GIVEN a canvas where an edit touched a bounded region
- WHEN that edit is undone, redone, or reached by a timeline jump
- THEN the highlight covers the bounding rectangle of the pixels that differ between the previous and restored states (the whole canvas when dimensions changed), is cleared by the next edit or document replacement, and never appears when nothing changed or the preference is disabled

#### Scenario: An interrupted jump highlights only what differs
- GIVEN a timeline jump whose target is evicted on the way, so the jump stops at another state of the same dimensions as the outgoing canvas
- WHEN the jump ends
- THEN the highlight covers only the pixels that differ from the outgoing canvas, and nothing is highlighted when they are identical

#### Scenario: Timeline jump avoids cloning when the outgoing state cannot be evicted
- GIVEN a timeline jump with transition effects enabled
- WHEN the history snapshot count and byte budget guarantee the outgoing state remains retained after the jump
- THEN the diff compares directly against the retained outgoing snapshot without cloning the canvas, cloning only when eviction is possible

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

### Requirement: Sidebar Palette Grid Fit, Slider Rail Contrast, Chip Selection, and Crisp Timeline Thumbnails
`crust-app` SHALL fit all 16 `PALETTE_16` swatches inside the 176pt sidebar (`8×2`, or `4×4` when large targets are enabled), render the contextual `02 // <TOOL>` pip gauge rail with `palette.viewport` fill against `palette.panel`, render `compact_labeled_chip_button` with `TileMode::Selected` when `enabled` and `selected == Some(true)` (including `Timeline`), and render timeline thumbnails with `TextureOptions::NEAREST` over a checkerboard backing while keeping tool `B` named `Pencil`.

#### Scenario: All 16 palette swatches fit inside the sidebar and pip gauge rail contrasts with PANEL
- GIVEN `PaintApp` rendered on Desktop or `wasm32` at default sidebar width (`176pt`)
- WHEN the left sidebar renders the contextual `02 // PENCIL` and `03 // COLORS` sections
- THEN all 16 `PALETTE_16` swatches lie within the sidebar's horizontal bounds (`8×2`, or `4×4` with large targets), the pip gauge rail uses a darker fill than `palette.panel`, and the section header reads `02 // PENCIL` while tool `B` remains `Pencil` in tooltips and the status bar

#### Scenario: Timeline toggle chip shows active styling and thumbnails use NEAREST over checkerboard
- GIVEN `PaintApp` with `show_history_timeline == true` and a canvas with transparent pixels
- WHEN the status bar and history timeline render
- THEN the `Timeline` chip (with bitmap `ActionGlyph::ChevronDown`) renders with `palette.accent_coral` selected fill, timeline thumbnail textures use `TextureOptions::NEAREST`, and a checkerboard quad is painted behind each fitted thumbnail

### Requirement: Dual Theme Selection with Dawn Signalis Default
`crust-app` SHALL support `UiTheme::DawnSignalis` (default) and `UiTheme::NocturneForge` (plus `A11yDark`/`A11yLight` below) in `interface.theme` (omitted JSON defaults to `DawnSignalis`), previewing live in `Settings -> Interface` and reverting on `Cancel`/`Escape`. `DawnSignalis` SHALL use exact `v1.1` tokens (`#161925`, `#1F2436`, `#0D101A`, `#2C324B`, `#E8ECF5`, `#9EA6BE`, `#687296`, `#323952`, `#A7A1DB`, `#FC6183`, `#FEE484`, `#7CABCC`, `#E1E49E`, `#FFA44E`, `#FF667A`).

#### Scenario: Omitted theme field loads Dawn Signalis and switching previews live
- GIVEN a v1 preferences JSON payload without `interface.theme` and an open `Settings -> Interface` tab
- WHEN preferences are loaded, the user selects `Nocturne Forge`, and either cancels or saves
- THEN omitted JSON defaults to `UiTheme::DawnSignalis`, switching updates the live `egui::Context` visuals immediately, `Cancel`/`Escape` restores `DawnSignalis`, and `Save` persists `NocturneForge`

### Requirement: Sharp Pixel Geometry, Corner Brackets, and Two-Tone Handles
When `DawnSignalis` is active, `crust-app` SHALL use `0px` frame and modal radii (`radius_frame = 0`, `radius_modal = 0`) and draw `paint_corner_brackets` L-reticles on selected tool tiles, modal windows, and the canvas viewport frame. Across all themes, `crust-app` SHALL render canvas and selection resize handles as `0px` two-tone high-contrast squares.

#### Scenario: Dawn Signalis applies zero radii, corner brackets, and two-tone square handles
- GIVEN `UiTheme::DawnSignalis` or `UiTheme::NocturneForge` active in `PaintApp`
- WHEN chrome, modals, the viewport, and canvas or selection resize handles render
- THEN `DawnSignalis` uses `0px` frame/modal radii and L-reticle corner brackets on selected tool tiles, modals, and the canvas border, while all themes draw `0px` two-tone outer/inner resize handles

### Requirement: Parameterized 7x7 Chrome Glyph Kit Without Hack Fallback
`pixel_icons.rs` SHALL expose `paint_bitmap_with` (cell size, optional `'*'` accent) and `7×7` `ActionGlyph` bitmaps (`ZoomIn`, `ZoomOut`, `ZoomFit`, `PixelGrid`, `ChevronDown`, `ChevronUp`, `OmniBar`, `ResetColors`, `Plus`, `Minus`, `Clean`, `Modified`, selection/transform). `chrome.rs`/`timeline.rs` SHALL paint them instead of raw Unicode chrome glyphs; status badges expose AccessKit `"modified"`/`"clean"` in every theme (`status_bar_summary()` keeps text glyphs); `theme.rs` drops `"Hack"`.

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

### Requirement: Help Auto-Update Toggle and Verified In-App Update Flow
`crust-app` SHALL persist `auto_update` (default `false`) and expose `Help -> Auto-Update`. Desktop SHALL skip startup checks when `false` and offer `Update Now` (`github.com/LesserLasagna/Crust/releases` HTTPS-only, `SHA256SUMS`, read-only fallback, atomic replace). `wasm32` checks same-origin `/version.json` on startup and `300s` focus return regardless of `auto_update` (zero third-party calls). `ConfirmUnsaved` guards restarts/reloads.

#### Scenario: Auto-Update toggle persists with default false and gates desktop startup checks
- GIVEN fresh `UserPreferences` on desktop or `wasm32`
- WHEN `Help -> Auto-Update` is inspected and toggled on or off
- THEN `auto_update` defaults to `false` (zero startup network calls on desktop; `wasm32` still checks only same-origin `/version.json` with zero third-party calls), toggling persists `"updates": { "auto_update": true }` across JSON/`localStorage` round-trips without clobbering revoked telemetry consent, and invalid values fall back to `false`

#### Scenario: Desktop Update Now verifies SHA-256, handles read-only installs, and guards dirty restart
- GIVEN a newer desktop release on `github.com/LesserLasagna/Crust/releases`
- WHEN `Update Now` runs against a mismatched `SHA256SUMS`, a read-only/shared-sticky install path, or a valid writable install with a dirty canvas or unplaced text draft
- THEN mismatched checksums fail before extraction, read-only/system/sticky paths report a clear fallback, and a valid replacement prompts `ConfirmUnsaved` before restarting (preserving drafts if canceled)

#### Scenario: WebAssembly checks same-origin version.json and guards Reload to Update
- GIVEN `crust-app` on `wasm32` with `connect-src 'self'`
- WHEN `Check for Updates...` compares same-origin `/version.json` against `running_version()` and the user clicks `Reload to Update` on a dirty canvas or unplaced text draft
- THEN zero third-party requests or cross-origin redirects occur and `Reload to Update` opens `ConfirmUnsaved` before reloading the page without a duplicate `beforeunload` prompt

### Requirement: Contextual Tool Options Section
`crust-app` SHALL render `02 // <TOOL>` options for all 9 tools: `Pencil`/`Eraser`/`Line` show a 1:1 stamp preview (`spark` overflow tick), `[-]`/`[+]` 8-block pip gauge (`[1,2,4,8,12,16,32,64]`), `1..=64 px` `DragValue`, and `10×10` pixel-dot cards (`[1,2,4,8,16,32]`); `Rect`/`Ellipse` add an `Outline`/`Filled` toggle; `Text` shows `[8,16,24,32,48,64]` presets and `Text size:`; `Select` shows 6 action tiles; `Fill`/`Eyedropper` show swatch and `#RRGGBB`/`RGB` telemetry.

#### Scenario: Contextual options swap dynamically across all 9 tools
- GIVEN `PaintApp` rendered in either `ContextualSidebar` or `SlimRailTopStrip` mode
- WHEN the user switches through `Pencil`, `Eraser`, `Line`, `Rect`, `Ellipse`, `Text`, `Select`, `Fill`, and `Eyedropper`
- THEN the options header reads `02 // <TOOL>` and exposes only the tool-appropriate stamp preview, pip gauge, pixel-dot cards, brush tip cards (`Pencil`/`Eraser`), `Outline`/`Filled` toggle, `Text` size presets (accessible before and during placement), `Select` 6-action grid (`Cut`/`Crop` enabled only with a selection), or `Fill`/`Eyedropper` color telemetry

#### Scenario: Pixel-dot presets, pip gauge, and stamp preview stay synchronized and DPI-safe
- GIVEN `Tool::Pencil`, `Tool::Eraser`, or `Tool::Line` active at `1.0`, `0.5`, or `0.25` ppp
- WHEN the user clicks `[-]`/`[+]`, clicks or drags the 8-block pip gauge, or selects a `10×10` pixel-dot card (`1`..`32`)
- THEN `style.size` updates immediately, the live 1:1 checkerboard stamp preview reflects the size and active color (showing a `spark` overflow tick when larger than the preview interior), and all bitmap cells stay strictly inside their tile bounds

### Requirement: Clean Color Controls Row with Reset and Hex Readout
`crust-app` SHALL render `03 // COLORS` with an overlapping FG/BG stack (click swaps), color picker, `Swap` icon button, `Reset B/W` icon button (`ActionGlyph::ResetColors` calling `reset_colors()` to set FG `#000000` and BG `#FFFFFF`), a framed `#RRGGBB` hex readout chip (`palette.viewport` fill, `palette.border_subtle` stroke), and the full 16-color palette (`4×4` in `ContextualSidebar` when large targets are enabled, `8×2` otherwise).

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
When `strong_focus_and_reduced_flash` is active, `crust-app` SHALL draw static `2.0`-pt outer focus rings (`palette.spark`, `StrokeKind::Outside`) on focused custom controls (including the current timeline tile, palette swatch, FG/BG stack, pip gauge, menu triggers/items, and modal buttons), set `text_cursor.blink = false`, suppress and clear `history_flash`, pair Icon + Shape + Word on status indicators, and expose widget-level AccessKit names verified via `egui_kittest`.

#### Scenario: Focus rings, reduced flash, and named AccessKit color labels behave deterministically
- GIVEN `AccessibilityConfig` with `strong_focus_and_reduced_flash` enabled in `PaintApp`
- WHEN custom controls receive keyboard focus, history steps via undo/redo, and AccessKit nodes are inspected
- THEN focused controls (including the current timeline tile) paint a static `2.0`-pt outer `palette.spark` stroke, `text_cursor.blink` is `false`, `history_flash` is suppressed, `PALETTE_16` swatches expose `<Color Name> (#RRGGBB)` labels, the FG/BG stack has an accessible label, and status indicators pair icon, shape, and word

### Requirement: Brush Tip Shape Selector and Live Preview
`crust-app` SHALL display five brush tip selector cards (`RND`, `SQR`, `1PX`, `DMD`, `DTH`) in `02 // PENCIL` / `02 // ERASER` options across both `ContextualSidebar` and `SlimRailTopStrip` on desktop and `wasm32`, render the 1:1 stamp preview via `crust_core::for_each_brush_stamp_pixel`, preserve stored `size` when `Pixel1px` is active, keep `Rect`/`Ellipse` outlines circular, and maintain WCAG AAA contrast.

#### Scenario: Selecting brush tip updates preview and stroke without altering stored size in 1PX mode
- GIVEN `PaintApp` with `Tool::Pencil` and brush size `5` on desktop or `wasm32`
- WHEN the user selects `1PX`, paints a point, and switches back to `SQR`
- THEN `1PX` paints a single pixel and previews `1x1` while stored brush size remains `5`, and switching to `SQR` restores a `5x5` square preview and stroke

#### Scenario: Shape tool outlines remain circular regardless of active brush tip
- GIVEN `PaintApp` with `BrushTip::Square` or `BrushTip::Dither` active
- WHEN `Tool::Rect` or `Tool::Ellipse` draws an outline
- THEN `PaintAppState` commits the outline using a circular `StrokeStyle` without applying the freehand brush tip

### Requirement: Non-Blocking Update Available Popup and Version Suppression
`crust-app` SHALL notify users of unsuppressed newer releases via a non-blocking top-right popup (deferred during drags, hidden without discarding behind modals) without mutating `modal`, `text_entry`, `selection`, `canvas`, or `history`, supporting session-only dismissal (`Dismiss`) and persisted `SemVer`-aware skip suppression (`Skip this version`), while `wasm32` checks only same-origin `/version.json` (`300s` focus cooldown, `connect-src 'self'`).

#### Scenario: Update popup suppresses skipped and dismissed versions while notifying on newer SemVer
- GIVEN `PaintAppState` with `UpdateCheckState::UpdateAvailable` for `0.2.0`
- WHEN the user calls `show_update_popup_from_check`, then either `dismiss_update_popup` (`Dismiss`) or `skip_update_popup_version` (`Skip this version`)
- THEN `modal`, `text_entry`, `selection`, `canvas`, and `history` remain unchanged, `Dismiss` suppresses `0.2.0` only for the current session, `Skip this version` persists `skipped_update_version` without clobbering newer revoked `telemetry_opt_in` and suppresses `0.2.0`, `v0.2.0`, and older versions (`0.1.9`), while a newer release (`0.2.1`) notifies again

#### Scenario: Clearing skipped update version re-enables notification
- GIVEN `UserPreferences` with `skipped_update_version` set to `"0.2.0"`
- WHEN `clear_skipped_update_version` runs
- THEN `skipped_update_version` clears to `None` and persists cleanly without clobbering newer revoked `telemetry_opt_in` or `auto_update`, allowing `0.2.0` to trigger `show_update_popup_from_check` again
