# Design: Fix Edit -> Paste Menu Action on WebAssembly

## Root Cause Analysis

On `wasm32`, `PaintApp::dispatch_shortcut(ShortcutCommand::Paste)` in `crates/crust-app/src/app.rs` calls `self.web_clipboard.take_shortcut_paste_handled()` before delegating to `self.state.handle_shortcut(ShortcutCommand::Paste)`.
- When the user clicks `Edit -> Paste` in the menu (`ui_edit_menu`) or triggers `Edit: Paste` in the Omni Bar, no browser `paste` DOM event occurred for that action, yet `shortcut_paste_handled` may still be `true` from an earlier `Ctrl+V` / `paste` event (or a prior frame), causing `dispatch_shortcut` to silently drop the menu click.
- Additionally, `Edit -> Paste` on `wasm32` must work seamlessly whether `navigator.clipboard.read()` succeeds, is denied/unavailable (falling back to the in-app `clipboard` buffer), or `clipboard_sync` is `LocalOnly` (e.g., when `Copy` succeeded in-app before `WritePng` resolved or after `CopyError`).

## Architecture & Fix Design

1. **Menu / Omni Bar vs Keyboard Paste Dispatch (`crates/crust-app/src/app.rs`, `web_clipboard.rs`)**:
   - Keep `take_shortcut_paste_handled()` scoped strictly to keyboard `Ctrl+V` / `egui::Event::Paste` deduplication (or clear any stale `shortcut_paste_handled` at the end of each frame), and ensure `Edit -> Paste` menu clicks and Omni Bar `Edit: Paste` invoke `self.state.handle_shortcut(ShortcutCommand::Paste)` directly without being suppressed by `shortcut_paste_handled`.
2. **In-App Clipboard Fallback & Status Feedback (`crates/crust-app/src/state/web_clipboard.rs`)**:
   - `paste_web_selection()` immediately places `self.clipboard` as a floating selection via `place_pasted_patch(local, None)` when `self.clipboard_sync == ClipboardSync::LocalOnly`.
   - When `self.clipboard_sync == ClipboardSync::Synced`, `paste_web_selection()` queues `WebClipboardIntent::ReadImage { seq, doc_gen }`. If the browser reports `PasteEmpty` or `PasteUnavailable`, `finish_web_clipboard_paste_empty` / `finish_web_clipboard_paste_unavailable` fall back cleanly to `self.clipboard` via `place_pasted_patch(local, None)` (updating `status_message` to `"Pasted selection"`), or report the non-failing status when no local buffer exists.
   - Committing the floating selection (`Enter`, click outside, or tool switch) pushes a single `"Paste"` `History` snapshot.
3. **CLI / OpenAPI / MCP Parity Verification**:
   - Verify `crust-cli select copy` / `crust-cli select paste`, `POST /v1/selection/copy` / `POST /v1/selection/paste`, and `crust-mcp` `selection_copy` / `selection_paste` with TDD parity tests.
