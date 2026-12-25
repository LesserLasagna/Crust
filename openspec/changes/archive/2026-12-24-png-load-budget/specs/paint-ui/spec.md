# Delta Specification: Paint UI

## MODIFIED Requirements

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
