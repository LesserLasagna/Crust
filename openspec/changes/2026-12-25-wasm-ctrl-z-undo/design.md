# Design: `Ctrl+Z` / `Ctrl+Y` Undo/Redo Shortcut Reliability

## Overview

1. **Shortcut Focus & Event Routing (`crates/crust-app/src/app.rs`, `state/commands.rs`)**:
   - Inspect `handle_shortcuts`, `shortcut_from_input`, `egui_wants_keyboard_input()` vs `text_edit_focused()`, and `COMMANDS` (`Undo` / `Redo` chord definitions) to ensure `Ctrl+Z`, `Ctrl+Y`, and `Ctrl+Shift+Z` are not swallowed when non-text chrome widgets (buttons, timeline tiles, menus) hold focus or after `Delete Selection` (`Del`/`Backspace`).
   - Preserve text-input isolation (when a `TextEdit` field is actively focused, `Ctrl+Z` is not hijacked from text editing) and modal suppression (when `modal != ActiveModal::None`, `Ctrl+Z` stays suppressed).
2. **Regression Testing (`crates/crust-app/`)**:
   - Add `egui_kittest` tests verifying `Ctrl+Z` and `Ctrl+Y` / `Ctrl+Shift+Z` after `Delete Selection` and brush/shape edits restore and re-apply canvas pixels identically to clicking the Undo/Redo buttons.
3. **CLI / OpenAPI / MCP Parity**:
   - Verify `crust-cli history undo` / `redo`, `POST /v1/history/undo` / `redo`, and `crust-mcp` `history_undo` / `history_redo` tests pass.
