# Proposal: Unsaved Changes Confirmation and Native File Dialog Evaluation

## Why

In Crust (`crates/crust-app`), triggering `New` (`File -> New...` or `Ctrl+N`), `Open` (`File -> Open...` or `Ctrl+O`), or closing the window (`File -> Quit` or window close button) currently discards unsaved edits immediately when `canvas.is_dirty()` is `true`.

Additionally, GitHub issue `#7` requests evaluating optional native OS file dialog integration alongside the built-in path modals while staying compatible with `rust-devcontainer` and `cargo deny` without requiring GTK C build headers.

## What Changes

- Add an unsaved-changes confirmation flow (`ActiveModal::ConfirmUnsaved`) in `crates/crust-app` for `New`, `Open`, and `Quit` when `canvas.is_dirty()` is `true`:
  - Offer **Save**, **Discard**, and **Cancel** choices.
  - When **Save** is chosen with an existing `active_path`, save immediately and continue the pending action if saving succeeds (retaining any I/O error without data loss if saving fails).
  - When **Save** is chosen on an untitled canvas (`active_path.is_none()`), record the pending action and transition cleanly into `ActiveModal::SaveAsPath`, executing the deferred action after `SaveAsPath` succeeds (or cancelling it if `SaveAsPath` is cancelled).
  - When **Discard** is chosen, discard dirty changes and execute the pending action immediately.
  - When **Cancel** (or `Escape`) is chosen, close the confirmation modal without losing canvas state or queued edits.
- Intercept native window close requests (`ctx.input(|i| i.viewport().close_requested())`) in `PaintApp` when `canvas.is_dirty()` and close has not yet been confirmed, cancelling the immediate close and prompting via `ConfirmUnsaved`.
- Document the native OS file dialog dependency evaluation in `design.md`, keeping the zero-dependency built-in path modals as the active implementation under our strict dependency policy (`AGENTS.md`).

## Out of Scope

- Adding external file-dialog crates (`rfd`, `ashpd`, `zbus`, GTK bindings) or native C build dependencies without explicit user dependency approval.
- Modifying `crust-core` canvas or PNG I/O internals.
