# Tasks: Unsaved Changes Confirmation and Native File Dialog Evaluation

- [x] Add `PendingAction` and `ActiveModal::ConfirmUnsaved` plus guarded transitions (`request_new_canvas`, `request_open_path`, `request_quit`, `confirm_unsaved_save`, `confirm_unsaved_discard`, `confirm_unsaved_cancel`) in `crates/crust-app/src/state.rs`.
- [x] Preserve the 1500-line per-file budget checked by `cargo xtask check` (extracting a helper module under `crates/crust-app/src/` if needed).
- [x] Wire `File -> New...`, `File -> Open...`, `File -> Quit`, `Ctrl+N`, `Ctrl+O`, viewport close interception (`CancelClose`), and the Forge-styled `Unsaved Changes` modal (`Save`, `Discard`, `Cancel`) in `crates/crust-app/src/app.rs`.
- [x] Preserve automatic focus of the first text field when transitioning from `ConfirmUnsaved` into `SaveAsPath`.
- [x] Add unit tests covering `Save` (saved path + untitled `SaveAsPath` flow + cancel), `Discard`, and `Cancel` for `New`, `Open`, and `Quit`, plus headless GUI tests in `crates/crust-app/tests/gui.rs`.
- [x] Verify `scripts/factory-intake unsaved-changes-and-dialog` and `scripts/in-container --no-fetch just gate` pass cleanly with >= 90% coverage.
