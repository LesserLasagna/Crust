# Design: Unsaved Changes Confirmation and Native File Dialog Evaluation

## State Machine (`PaintAppState`)

### Data Types

```rust
pub(crate) enum PendingAction {
    NewCanvas,
    OpenPath,
    Quit,
}
```

Add `ActiveModal::ConfirmUnsaved { action: PendingAction }` and fields on `PaintAppState`:
- `pending_after_save: Option<PendingAction>`: stores the deferred action when the user picks **Save** inside `ConfirmUnsaved` for an untitled document and transitions into `ActiveModal::SaveAsPath`.
- `should_quit: bool` (already exists): remains `false` until `Quit` is requested on a clean canvas or explicitly confirmed via `Save` / `Discard`.

### Transitions

1. **Guarded entry points**:
   - `request_new_canvas(&mut self)`
   - `request_open_path(&mut self)`
   - `request_quit(&mut self)`
   - Each cancels any active stroke (`self.cancel_stroke()`). If `!self.canvas.is_dirty()`, clear `pending_after_save` and execute immediately (`open_new_modal()`, `open_load_modal()`, or set `self.should_quit = true`). If `self.canvas.is_dirty()`, set `self.pending_after_save = None` and open `ActiveModal::ConfirmUnsaved { action }`.
2. **Shortcut & menu wiring**:
   - `ShortcutCommand::New` -> `request_new_canvas()`
   - `ShortcutCommand::Open` -> `request_open_path()`
   - `File -> New...`, `File -> Open...`, `File -> Quit` -> guarded entry points (`request_*`).
3. **Modal actions on `ConfirmUnsaved { action }`**:
   - `confirm_unsaved_save(&mut self)`:
     - Extract `action` from `ActiveModal::ConfirmUnsaved`; return early otherwise.
     - If `self.active_path` is `Some(_)`, run `self.save()`. If `self.canvas.is_dirty()` cleared (`!self.canvas.is_dirty()`), close modal and execute `action`; otherwise keep modal open / surface `self.status_message` error without discarding edits.
     - If `self.active_path` is `None`, set `self.pending_after_save = Some(action)` and call `self.open_save_as_modal()`.
   - `confirm_unsaved_discard(&mut self)`:
     - Extract `action` from `ActiveModal::ConfirmUnsaved`, clear `self.pending_after_save`, close modal (`ActiveModal::None`), and execute `action` immediately (`Quit` sets `self.should_quit = true` even though canvas remains dirty).
   - `confirm_unsaved_cancel(&mut self)` / `close_modal(&mut self)`:
     - Clear `self.pending_after_save = None` and set `self.modal = ActiveModal::None`.
4. **Deferred continuation in `confirm_save_as_path(&mut self)`**:
   - On successful save in `confirm_save_as_path`, take `self.pending_after_save.take()` and execute `execute_pending_action(action)` (opening `NewCanvas`, opening `OpenPath`, or setting `self.should_quit = true`).
   - On validation error or `save_png` error, keep `SaveAsPath` open and retain `pending_after_save` so the user can fix the path or press Cancel (which clears `pending_after_save`).
   - Also clear `self.pending_after_save = None` when opening `NewCanvas`, `ResizeCanvas`, `OpenPath`, or direct `SaveAsPath` independently.

## Viewport Close Interception (`PaintApp`)

In `PaintApp::render_ui`:
- Check `ctx.input(|i| i.viewport().close_requested())`.
- When close is requested and `!self.state.should_quit`:
  - If `self.state.canvas.is_dirty()`: send `ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose)` and call `self.state.request_quit()`.
  - Otherwise: set `self.state.should_quit = true`.
- Track modal variant transitions (not only open vs. closed) in `PaintApp::ui_modals` so transitioning directly from `ConfirmUnsaved` into `SaveAsPath` still focuses the `PNG file path:` text input cleanly.
- Render `ConfirmUnsaved` with **Save** (primary Coral button), **Discard**, and **Cancel** buttons, supporting `Escape` to cancel and `Enter` on **Save**.

## Native OS File Dialog Evaluation

Issue `#7` asks to evaluate optional native OS file dialogs compatible with `rust-devcontainer` (no GTK C headers) and `cargo deny`:
- **Option A (`rfd` default GTK3 backend)**: Requires `libgtk-3-dev` / `pkg-config` C headers at compile time, which violates `rust-devcontainer`'s minimal headerless image and fails offline container builds.
- **Option B (`rfd` with `xdg-portal` + `zbus`, `default-features = false`)**: Pure-Rust D-Bus portal client without GTK C headers, avoiding C dependencies, *but* pulls in `rfd` plus async/D-Bus transitive crates (`zbus`, `async-io`, etc.) that are not in the pinned `Cargo.lock` and require explicit dependency approval (`AGENTS.md`) plus license/advisory audit updates.
- **Decision for WI-008**: Keep Crust's built-in `OpenPath` and `SaveAsPath` modals as the active zero-dependency path UI in this change, isolated behind `PaintAppState::request_open_path` and `PaintAppState::open_save_as_modal` so an optional feature-gated `rfd` (`xdg-portal`) adapter can plug in cleanly in a dedicated dependency-approved follow-up without changing the unsaved-changes state machine.
