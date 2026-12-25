# Design: Fix Edit -> Paste Menu Action on WebAssembly

## Dispatch & Fallback Architecture

1. **Menu / Omni Bar vs Keyboard Paste Dispatch (`crates/crust-app/src/app.rs`, `web_clipboard.rs`)**:
   - `Edit -> Paste` (`ui_edit_menu`) and Omni Bar `Edit: Paste` route via `run_omni_command -> state.run_omni_command -> paste_selection() -> paste_web_selection()`, bypassing `dispatch_shortcut`'s `take_shortcut_paste_handled()` gate.
   - Browser `pointerdown` and `keydown` listeners in `web_clipboard.rs` reset `shortcutPasteHandledByEvent` before any menu click or Omni Bar `Enter`, ensuring keyboard `Ctrl+V` deduplication never suppresses menu or Omni Bar paste actions.
2. **In-App Clipboard Fallback & Status Feedback (`crates/crust-app/src/state/web_clipboard.rs`)**:
   - `paste_web_selection()` immediately places `self.clipboard` as a floating selection via `place_pasted_patch(local, None)` when `self.clipboard_sync == ClipboardSync::LocalOnly`.
   - When `self.clipboard_sync == ClipboardSync::Synced`, `paste_web_selection()` queues `WebClipboardIntent::ReadImage { seq, doc_gen }`. If the browser reports `PasteEmpty` or `PasteUnavailable`, `finish_web_clipboard_paste_empty` / `finish_web_clipboard_paste_unavailable` fall back cleanly to `self.clipboard` via `place_pasted_patch(local, None)` (updating `status_message` to `"Pasted selection"`), or report the non-failing status when no local buffer exists.
   - Committing the floating selection (`Enter`, click outside, or tool switch) pushes a single `"Paste"` `History` snapshot.
3. **CLI / OpenAPI / MCP Parity Verification**:
   - `crates/crust-cli/src/tests.rs` (`select_copy_and_paste_dispatch_live_routes_and_reject_headless`) verifies `crust-cli select copy` and `crust-cli select paste` against `POST /v1/selection/copy` and `POST /v1/selection/paste` with Bearer auth and headless rejection, matching `crates/crust-app/src/api/tests.rs` and `crates/crust-mcp/src/tests.rs`.
