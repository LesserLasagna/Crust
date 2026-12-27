# Tasks: Add Selection Resize/Move Handles and Alpha Compositing

## 1. Spec-First (`spec-architect`)
- [x] Author `openspec/changes/archive/2026-12-25-selection-handles-alpha/` (`proposal.md`, `design.md`, `tasks.md`, and delta `specs/`).
- [x] Validate with `scripts/check-spec-first cross-specs`.

## 2. Core + CLI + OpenAPI + MCP TDD (`core-cli-mcp`)
- [ ] Write failing tests in `crates/crust-core/` for `SelectionBuffer::resize_stretch` (upscale, downscale, `1x1`, zero/over-budget rejection).
- [ ] Implement `SelectionBuffer::resize_stretch` in `crates/crust-core/src/selection.rs`.
- [ ] Write failing tests in `crates/crust-app/src/api/tests.rs`, `crates/crust-cli/src/tests.rs`, and `crates/crust-mcp/src/tests.rs` for `POST /v1/selection/resize`, `POST /v1/selection/paste` (`width`/`height`/`alpha`), `crust-cli select resize`/`select paste`, and `crust-mcp` `selection_resize`/`selection_paste`.
- [ ] Implement `POST /v1/selection/resize` and `POST /v1/selection/paste` extensions in `openapi/crust-api.yaml` and `crates/crust-app/src/api/`, `crust-cli`, and `crust-mcp`.
- [ ] Verify `scripts/in-container just check` passes.

## 3. Desktop GUI + WebAssembly UI TDD (`app-wasm`)
- [ ] Write failing `PaintAppState` and `egui_kittest` tests in `crates/crust-app/` for drag-to-move inside active selection, 8-point selection resize handles (including `Shift` aspect-ratio lock, `Escape` cancel, single-undo commit), and alpha-composited paste preview/commit.
- [ ] Implement 8-point selection resize handles and alpha-aware paste in `crates/crust-app/`.
- [ ] Verify `scripts/in-container just check` and `scripts/in-container just build-wasm` pass.

## 4. Docs & Auto-Wiki
- [ ] Update `README.md` / `scripts/build-wiki` if user-facing selection handle shortcuts/workflows are documented, and verify `scripts/test-build-wiki`.

## 5. E2E & Quality Gate Verification (`verifier`)
- [ ] Run `scripts/check-spec-first cross-specs` and `scripts/check-spec-first pr-diff --base main --head HEAD`.
- [ ] Run `scripts/in-container just gate` and confirm `gate: PASSED, every step ran`.
- [ ] Verify CLI, MCP, Desktop `egui_kittest`, and WASM bundle end-to-end.
