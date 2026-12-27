# Tasks: Fix Edit -> Paste Menu Action on WebAssembly

## 1. Spec-First (`spec-architect`)
- [x] Author `openspec/changes/archive/2026-12-25-wasm-edit-paste/` (`proposal.md`, `design.md`, `tasks.md`, and delta `specs/paint-ui/spec.md` modifying `WebAssembly Browser Clipboard Image Copy and Paste`).
- [x] Validate with `scripts/check-spec-first cross-specs`.

## 2. Core + CLI + OpenAPI + MCP Parity TDD (`core-cli-mcp`)
- [x] Add CLI parity tests in `crates/crust-cli/src/tests.rs` (`select_copy_and_paste_dispatch_live_routes_and_reject_headless`) alongside existing `POST /v1/selection/copy`/`paste` and `crust-mcp` `selection_copy`/`selection_paste` tests.
- [x] Verify `scripts/in-container just check` passes.

## 3. Desktop GUI + WebAssembly UI TDD (`app-wasm`)
- [x] Trace `wasm32` `Edit -> Paste` / Omni Bar `Edit: Paste` routing (`run_omni_command -> paste_selection -> paste_web_selection`) and fallback behavior (`ClipboardSync::LocalOnly`, `PasteEmpty`, `PasteUnavailable`).
- [x] Add regression tests in `crates/crust-app/src/state/tests/web_clipboard.rs` (`web_edit_paste_after_copy_falls_back_to_in_app_buffer_with_single_undo`) and `crates/crust-app/tests/gui.rs` (`edit_menu_and_omni_bar_paste_after_copy_flow`).
- [x] Verify `scripts/in-container just check` and `scripts/in-container just build-wasm` pass.

## 4. E2E & Quality Gate Verification (`verifier`)
- [ ] Run `scripts/check-spec-first cross-specs` and `scripts/check-spec-first pr-diff --base main --head HEAD`.
- [ ] Run `scripts/in-container just gate` and confirm `gate: PASSED, every step ran`.
- [ ] Verify CLI, MCP, Desktop `egui_kittest`, and WASM bundle end-to-end.
