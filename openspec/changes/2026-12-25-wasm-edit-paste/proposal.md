# Proposal: Fix Edit -> Paste Menu Action on WebAssembly

## Why

GitHub issue `#189` reports that clicking `Edit -> Paste` (or triggering `Paste` from the Omni Bar) after copying a selection (`Ctrl+C` or `Edit -> Copy`) fails to paste the selection on WebAssembly (`wasm32`). In `crates/crust-app/src/app.rs`, `dispatch_shortcut(ShortcutCommand::Paste)` on `wasm32` gates execution on `web_clipboard.take_shortcut_paste_handled()`, which is intended only to suppress duplicate handling of a browser `Ctrl+V` / `paste` event—not menu or Omni Bar invocations—and `paste_web_selection()` / `WebClipboardBridge` must reliably paste from the browser clipboard or fall back cleanly to the in-app clipboard buffer when `navigator.clipboard.read()` is unavailable, empty, or denied.

## What Changes

- **`crust-app` (`paint-ui`)**:
  - Ensure `Edit -> Paste` menu clicks and Omni Bar `Edit: Paste` always reach `paste_web_selection()` on `wasm32` without being swallowed by stale `shortcut_paste_handled` state from earlier browser `paste` events.
  - Ensure `paste_web_selection()` and `WebClipboardBridge` on `wasm32` either read the browser clipboard image (`navigator.clipboard.read()`) or fall back cleanly to the in-app `clipboard` buffer (`ClipboardSync::LocalOnly`, `PasteEmpty`, or `PasteUnavailable`), placing a floating selection at `(0, 0)`, updating `status_message` (`"Pasted selection"`), and recording a single `"Paste"` history step upon commit.
  - Add `egui_kittest` and `state/tests/web_clipboard.rs` regression tests covering `Edit -> Copy` -> `Edit -> Paste` (including after prior `paste` events and with `navigator.clipboard.read()` denied/unavailable).
- **`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp` (`crust-cli`, `crust-api`, `crust-mcp`)**:
  - Verify and add/confirm TDD parity tests for `crust-cli select copy` / `crust-cli select paste`, `POST /v1/selection/copy` / `POST /v1/selection/paste`, and `crust-mcp` `selection_copy` / `selection_paste`.

Out of scope: adding new `WebClipboardIntent` variants, changing desktop OS clipboard behavior, or altering `openapi/crust-api.yaml` schemas (already matching).

## Cross-Spec Impact

- `paint-ui`: adds `WebAssembly Edit Menu Paste Reliability` clarifying that `Edit -> Paste` and Omni Bar `Edit: Paste` on `wasm32` never get suppressed by prior keyboard `paste` event flags, fall back to the in-app clipboard when browser clipboard reads are unavailable/denied/empty, and commit as a single `"Paste"` undo step.
- `crust-cli`, `crust-api`, `crust-mcp`: unchanged contracts; parity tests verify `select copy` / `select paste` and `selection_copy` / `selection_paste` consistency.
- All other specs (`canvas-core`, `png-io`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- **Desktop GUI (`crust-app`)**: `Edit -> Paste`, `Ctrl+V`, and Omni Bar `Edit: Paste` paste the OS or in-app clipboard image as a floating selection at `(0, 0)` with `"Pasted selection"` status and single-step `"Paste"` undo on commit.
- **WebAssembly (`wasm32`)**: `Edit -> Paste`, `Ctrl+V`, and Omni Bar `Edit: Paste` read the browser clipboard (`navigator.clipboard.read()` / `paste` event) or fall back to the in-app clipboard buffer when denied, unavailable, or `LocalOnly`, placing the identical floating selection with `"Pasted selection"` status and single-step `"Paste"` undo on commit.
- **CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)**: `crust-cli select copy` / `crust-cli select paste`, `POST /v1/selection/copy` / `POST /v1/selection/paste`, and `crust-mcp` `selection_copy` / `selection_paste` maintain full parity for selection copy/paste.
