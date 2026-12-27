# Tasks: Ensure `Ctrl+Z` / `Ctrl+Y` Undo/Redo Shortcut Reliability

## 1. Spec-First (`spec-architect`)
- [x] Author `openspec/changes/archive/2026-12-25-wasm-ctrl-z-undo/` (`proposal.md`, `design.md`, `tasks.md`, and delta `specs/paint-ui/spec.md` modifying `Keyboard Shortcuts with Modal Input Suppression`).
- [x] Validate with `scripts/check-spec-first cross-specs`.

## 2. Core + CLI + OpenAPI + MCP Parity (`core-cli-mcp`)
- [ ] Verify `crust-cli history undo`/`redo`, `POST /v1/history/undo`/`redo`, and `crust-mcp` `history_undo`/`history_redo` parity tests pass.
- [ ] Verify `scripts/in-container just check` passes.

## 3. Desktop GUI + WebAssembly UI TDD (`app-wasm`)
- [ ] Diagnose why `Ctrl+Z` (and `Ctrl+Y`/`Ctrl+Shift+Z`) could fail or be swallowed vs the Undo button (including after `Delete Selection` or non-text widget focus).
- [ ] Write failing `egui_kittest` / state regression tests in `crates/crust-app/` and fix `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` dispatch.
- [ ] Verify `scripts/in-container just check` and `scripts/in-container just build-wasm` pass.

## 4. E2E & Quality Gate Verification (`verifier`)
- [ ] Run `scripts/check-spec-first cross-specs` and `scripts/check-spec-first pr-diff --base main --head HEAD`.
- [ ] Run `scripts/in-container just gate` and confirm `gate: PASSED, every step ran`.
- [ ] Verify CLI, MCP, Desktop `egui_kittest`, and WASM bundle end-to-end.
