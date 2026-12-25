# Delta Specification: Paint UI

## MODIFIED Requirements

### Requirement: Text Tool Placement Overlay
`crust-app` SHALL expose `Tool::Text` (`T`) opening a `Place Text` overlay on primary click with a multi-line text field (`Shift+Enter` newline), `Font size` (`8..=128` px), `Left`/`Center`/`Right` alignment, and foreground (`Text color:`) and outline (`0..=8` px, `Outline color:`) controls, showing a draggable, non-mutating live preview.

#### Scenario: T shortcut and canvas click open the overlay
- GIVEN the rendered application with no modal open
- WHEN `T` is pressed and the canvas receives a primary click
- THEN `Tool::Text` is active, the `Place Text` overlay shows a focused multi-line `Text:` field, `Font size:`, alignment, `Text color:`, outline width, and `Outline color:` controls, and the canvas stays clean

#### Scenario: Typing updates the live preview only
- GIVEN an open text entry at `origin`
- WHEN text is typed or the font size changes
- THEN `display_rgba()` equals the canvas with `draw_text(origin, text, primary_color, font_size)` applied while `canvas.is_dirty()` and `history.can_undo()` stay unchanged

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
