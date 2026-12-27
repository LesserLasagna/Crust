# Tasks: Enhance Text Tool for Memes

## 1. Spec-First (`spec-architect`)
- [x] Author `openspec/changes/archive/2026-12-25-meme-text/` (`proposal.md`, `design.md`, `tasks.md`, and delta `specs/`).
- [x] Validate with `scripts/check-spec-first cross-specs`.

## 2. Core + CLI + OpenAPI + MCP TDD (`core-cli-mcp`)
- [x] Write failing tests in `crates/crust-core/` for `TextAlign` (`Left`, `Center`, `Right`), `TextStyle` (`outline_width`, `outline_color`), `draw_text_styled`, and `copy_rgba_with_text_preview_styled`.
- [x] Implement `TextAlign`, `TextStyle`, `draw_text_styled`, `copy_rgba_with_text_preview_styled`, and `text_extent_styled` in `crates/crust-core/src/text.rs`.
- [x] Write failing tests in `crates/crust-app/src/api/tests.rs`, `crates/crust-cli/src/tests.rs`, and `crates/crust-mcp/src/tests.rs` for `align`, `outline_width`, and `outline_color` on `POST /v1/draw/text`, `crust-cli draw text`, and `crust-mcp` `draw_text`.
- [x] Implement `align`, `outline_width`, and `outline_color` in `openapi/crust-api.yaml`, `crates/crust-app/src/api/`, `crust-cli`, and `crust-mcp`.
- [x] Verify `scripts/in-container just check` passes.

## 3. Desktop GUI + WebAssembly UI TDD (`app-wasm`)
- [x] Write failing `PaintAppState` and `egui_kittest` tests in `crates/crust-app/` for multi-line `Place Text` (`Shift+Enter` newline, `Enter` commit), alignment selector, foreground/outline color & width controls, and dragging the live text preview on the canvas.
- [x] Implement multi-line `Place Text` controls and canvas preview dragging in `crates/crust-app/`.
- [x] Verify `scripts/in-container just check` and `scripts/in-container just build-wasm` pass.

## 4. E2E & Quality Gate Verification (`verifier`)
- [ ] Run `scripts/check-spec-first cross-specs` and `scripts/check-spec-first pr-diff --base main --head HEAD`.
- [ ] Run `scripts/in-container just gate` and confirm `gate: PASSED, every step ran`.
- [ ] Verify CLI, MCP, Desktop `egui_kittest`, and WASM bundle end-to-end.

## 5. Docs & Auto-Wiki (`spec-architect`)
- [x] Document meme Text tool options (`Shift+Enter` multi-line, `Left`/`Center`/`Right` alignment, foreground/outline width & color, preview drag-to-move, CLI/API/MCP options) in `README.md` and `scripts/build-wiki`.
- [x] Verify `scripts/test-build-wiki` passes.
