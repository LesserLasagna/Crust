# Proposal: Fix Edit -> Paste Menu Action on WebAssembly

## Why

GitHub issue `#189` reports that clicking `Edit -> Paste` (or triggering `Edit: Paste` from the Omni Bar) after copying a selection (`Ctrl+C` or `Edit -> Copy`) fails to paste the selection on WebAssembly (`wasm32`). We must ensure that `Edit -> Paste` and Omni Bar `Edit: Paste` reliably invoke `paste_web_selection()`, fall back cleanly to the in-app clipboard buffer when `navigator.clipboard.read()` is unavailable, empty, or denied, and have end-to-end regression coverage across `crust-app`, `crust-cli`, and `crust-mcp`.

## What Changes

- **`crust-app` (`paint-ui`)**:
  - Verify and document that `Edit -> Paste` and Omni Bar `Edit: Paste` route via `run_omni_command -> state.run_omni_command -> paste_selection() -> paste_web_selection()` (bypassing `dispatch_shortcut`'s `take_shortcut_paste_handled` gate), while `paste_web_selection()` and `WebClipboardBridge` fall back cleanly to the in-app `clipboard` buffer (`ClipboardSync::LocalOnly`, `PasteEmpty`, or `PasteUnavailable`), placing a floating selection at `(0, 0)` with `"Pasted selection"` status feedback and a single `"Paste"` history step on commit.
  - Add regression tests in `crates/crust-app/src/state/tests/web_clipboard.rs` (`web_edit_paste_after_copy_falls_back_to_in_app_buffer_with_single_undo`) and `crates/crust-app/tests/gui.rs` (`edit_menu_and_omni_bar_paste_after_copy_flow`).
- **`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp` (`crust-cli`, `crust-api`, `crust-mcp`)**:
  - Add live-route and headless-rejection parity tests in `crates/crust-cli/src/tests.rs` (`select_copy_and_paste_dispatch_live_routes_and_reject_headless`) alongside existing `crust-app/src/api/tests.rs` and `crust-mcp/src/tests.rs` coverage for `select copy` / `select paste`.

Out of scope: adding new `WebClipboardIntent` variants, changing desktop OS clipboard behavior, or altering `openapi/crust-api.yaml` schemas (already matching).

## Cross-Spec Impact

- `paint-ui`: modifies `WebAssembly Browser Clipboard Image Copy and Paste` to cover Omni Bar `Edit: Paste` alongside `Edit -> Paste` and `Ctrl+V`, non-suppression by prior `paste` deduplication flags, and `"Pasted selection"` / `"Paste"` single-undo fallback behavior.
- `crust-cli`, `crust-api`, `crust-mcp`: unchanged contracts; CLI parity tests verify `crust-cli select copy` / `select paste` live HTTP dispatch and headless rejection.
- All other specs (`canvas-core`, `png-io`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- **Desktop GUI (`crust-app`)**: `Edit -> Paste`, `Ctrl+V`, and Omni Bar `Edit: Paste` paste the OS or in-app clipboard image as a floating selection at `(0, 0)` with `"Pasted selection"` status and single-step `"Paste"` undo on commit.
- **WebAssembly (`wasm32`)**: `Edit -> Paste`, `Ctrl+V`, and Omni Bar `Edit: Paste` read the browser clipboard (`navigator.clipboard.read()` / `paste` event) or fall back to the in-app clipboard buffer when denied, unavailable, or `LocalOnly`, placing the identical floating selection with `"Pasted selection"` status and single-step `"Paste"` undo on commit.
- **CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)**: `crust-cli select copy` / `crust-cli select paste`, `POST /v1/selection/copy` / `POST /v1/selection/paste`, and `crust-mcp` `selection_copy` / `selection_paste` maintain full parity for selection copy/paste.
