# Delta Specification: Paint UI

## MODIFIED Requirements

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
