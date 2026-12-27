# Tasks: WebAssembly Save `<a download>` Fallback

## 1. Spec-First (`spec-architect`)
- [x] Author `openspec/changes/archive/2026-12-25-wasm-save-fallback/` (`proposal.md`, `design.md`, `tasks.md`, and delta `specs/paint-ui/spec.md` modifying `WebAssembly Browser File Open, Save, and Drag-and-Drop`).
- [x] Validate with `scripts/check-spec-first cross-specs`.

## 2. Core + CLI + OpenAPI + MCP Parity TDD (`core-cli-mcp`)
- [ ] Verify/ensure `crust-cli canvas save`/`canvas png`, `POST /v1/canvas/save`/`GET /v1/canvas/png`, and `crust-mcp` `canvas_save`/`canvas_png` parity tests pass.
- [ ] Verify `scripts/in-container just check` passes.

## 3. Desktop GUI + WebAssembly UI TDD (`app-wasm`)
- [ ] Write failing tests in `crates/crust-app/src/web_io.rs` / `state/tests/web_io.rs` for non-`AbortError` `showSaveFilePicker` fallback to `<a download>` vs `AbortError` cancel.
- [ ] Implement automatic `<a download>` Blob fallback in `crates/crust-app/src/web_io.rs` when `showSaveFilePicker` is unavailable or fails with a non-`AbortError` error.
- [ ] Verify `scripts/in-container just check` and `scripts/in-container just build-wasm` pass.

## 4. E2E & Quality Gate Verification (`verifier`)
- [ ] Run `scripts/check-spec-first cross-specs` and `scripts/check-spec-first pr-diff --base main --head HEAD`.
- [ ] Run `scripts/in-container just gate` and confirm `gate: PASSED, every step ran`.
- [ ] Verify CLI, MCP, Desktop `egui_kittest`, and WASM bundle end-to-end.
