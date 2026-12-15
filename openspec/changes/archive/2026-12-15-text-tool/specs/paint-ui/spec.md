# Delta Specification: Paint UI

## ADDED Requirements

### Requirement: Text Tool Placement Overlay
`crust-app` SHALL expose `Tool::Text` as a `Text` tool button and the `T` shortcut; a primary click on the canvas SHALL open a `Place Text` overlay at that point with a text field and a `Font size` control (`8..=128` px), showing a live non-mutating preview and placement outline in `primary_color`.

#### Scenario: T shortcut and canvas click open the overlay
- GIVEN the rendered application with no modal open
- WHEN `T` is pressed and the canvas receives a primary click
- THEN `Tool::Text` is active, the `Place Text` overlay shows a focused `Text:` field and a `Font size:` control, and the canvas stays clean

#### Scenario: Typing updates the live preview only
- GIVEN an open text entry at `origin`
- WHEN text is typed or the font size changes
- THEN `display_rgba()` equals the canvas with `draw_text(origin, text, primary_color, font_size)` applied while `canvas.is_dirty()` and `history.can_undo()` stay unchanged

### Requirement: Text Commit and Cancel Lifecycle
`PaintAppState` SHALL commit a text entry on `Enter`, `Place`, switching tools, saving, or clicking elsewhere with the Text tool, rasterizing it in `primary_color` and pushing exactly one `History` snapshot only when pixels change; `Escape`, `Cancel`, undo, redo, and other canvas-replacing actions SHALL discard it without mutating the canvas.

#### Scenario: Confirm rasterizes text as one undoable snapshot
- GIVEN an open text entry containing visible text
- WHEN `Enter` (or `Place`) confirms it
- THEN the canvas pixels equal the preview, `history.undo_len()` grows by exactly one, and a single `undo()` restores the pre-text canvas

#### Scenario: Escape cancels placement without mutating the canvas
- GIVEN an open text entry containing text
- WHEN `Escape` (`CancelOrCloseModal`) or `Cancel` is triggered
- THEN the entry closes, canvas pixels and `is_dirty()` are unchanged, and no history snapshot is pushed

#### Scenario: Empty text confirms as a no-op
- GIVEN an open text entry that is empty or whitespace-only
- WHEN it is confirmed
- THEN the entry closes without pushing history or dirtying the canvas
