# Delta Specification: Paint UI — Rectangular Selection

## ADDED Requirements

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
`crust-app` SHALL expose `Cut` (`Ctrl+X`), `Copy` (`Ctrl+C`), `Paste` (`Ctrl+V`), `Delete` (`Delete`/`Backspace`), and `Crop to Selection` in the `Edit` menu and shortcut handler, suppressing shortcuts while any modal is open.

#### Scenario: Copy and paste floating selection
- GIVEN an active `SelectionRect` on the canvas
- WHEN `Copy` and then `Paste` are triggered
- THEN a floating selection holding the copied pixels appears at `(0, 0)` ready to position and commit, while `Ctrl+X`/`Ctrl+C`/`Ctrl+V`/`Delete`/`S` remain ignored during open modals

#### Scenario: Cut, Delete, and Crop mutate canvas with undo support
- GIVEN an active selection
- WHEN `Cut`, `Delete`, or `CropToSelection` is triggered
- THEN the canvas updates (`Cut` also populates the in-app clipboard) and `undo()` restores the prior canvas and dimensions
