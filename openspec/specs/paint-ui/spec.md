# Specification: Paint UI

## Purpose

Defines Crust's minimal desktop Paint interface built on pure-Rust `eframe` (`glow`/`x11`/`wayland`) with headless-testable state in `PaintAppState`.

## Requirements

### Requirement: Headless-Testable Application State Separation
`crust-app` SHALL isolate tool selection, stroke lifecycle, zoom, color state, modal state, file orchestration, shortcuts, and status formatting inside `PaintAppState`, keeping `eframe::App` rendering glue minimal.

#### Scenario: Default application state initialization
- GIVEN a freshly constructed `PaintAppState::new()`
- WHEN inspected before user edits
- THEN it holds a clean `800x600` white canvas, `Tool::Pencil`, brush size `1`, black foreground, white background, `1.0` zoom, and no active modal

### Requirement: Classic Paint Layout and Crisp Pixel Viewport
`crust-app` SHALL present a top menu bar (`File`, `Edit`, `View`), left tool and color panel (`PALETTE_16`, FG/BG swatches, swap, RGB picker), bottom status bar, and central scrollable viewport with checkerboard backdrop and nearest-neighbor `0.25x` to `16x` zoom.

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

### Requirement: Built-In Modals and PNG File Lifecycle
`crust-app` SHALL provide built-in modal dialogs for `NewCanvas`, `ResizeCanvas`, `OpenPath`, and `SaveAsPath` with inline validation errors, clearing `is_dirty()` on successful save and resetting history on `New` or `Open`.

#### Scenario: Invalid modal input preserves state and surfaces error
- GIVEN an open `NewCanvas`, `ResizeCanvas`, `OpenPath`, or `SaveAsPath` modal
- WHEN invalid dimensions, empty paths, or unreadable PNG paths are confirmed
- THEN the modal stays open with a descriptive inline `error` and leaves the existing canvas and undo history intact

#### Scenario: Save As, edit, save, and reopen round-trip
- GIVEN a modified canvas with no active path
- WHEN `SaveAsPath` saves to a temporary PNG file, another edit is made, `save()` runs, and `OpenPath` reloads it
- THEN `is_dirty()` clears on each save, `active_path` persists, and reloading restores exact pixels with cleared history

### Requirement: Keyboard Shortcuts with Modal Input Suppression
`PaintAppState` SHALL support undo/redo (`Ctrl+Z`, `Ctrl+Y`, `Ctrl+Shift+Z`), file shortcuts (`Ctrl+N`, `Ctrl+O`, `Ctrl+S`, `Ctrl+Shift+S`), tool keys (`B`, `E`, `G`, `L`, `R`, `O`, `I`), brush sizing (`[`, `]`), zoom (`Ctrl+=`, `Ctrl+-`, `Ctrl+0`), and `Escape`, suppressing non-`Escape` shortcuts while a modal is open.

#### Scenario: Non-Escape shortcuts ignored during modal input
- GIVEN an open modal in `PaintAppState`
- WHEN `ShortcutCommand::SelectTool` or `ShortcutCommand::Undo` is dispatched
- THEN the shortcut is ignored, whereas `ShortcutCommand::CancelOrCloseModal` closes the modal
