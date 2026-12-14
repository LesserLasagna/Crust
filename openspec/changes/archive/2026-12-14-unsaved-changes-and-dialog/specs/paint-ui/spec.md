# Delta Specification: Paint UI

## ADDED Requirements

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
