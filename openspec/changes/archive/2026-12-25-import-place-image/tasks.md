# Tasks: Import / Place Image onto Existing Canvas

## 1. Spec-First (`spec-architect`)
- [x] Author `openspec/changes/archive/2026-12-25-import-place-image/` (`proposal.md`, `design.md`, `tasks.md`, and delta `specs/`).
- [x] Validate with `scripts/openspec validate --all --strict --no-interactive` and `scripts/check-spec-first cross-specs`.

## 2. Core + CLI + OpenAPI + MCP TDD (`core-cli-mcp`)
- [x] Write failing tests in `crates/crust-core/` for `Canvas::composite_region` and `Canvas::copy_rgba_with_composite_preview` (opaque, transparent `alpha == 0`, semi-transparent Porter-Duff `source-over`, negative/out-of-bounds clipping, non-mutating preview).
- [x] Implement `composite_region` and `copy_rgba_with_composite_preview` in `crates/crust-core/src/selection.rs`.
- [x] Write failing tests in `crates/crust-app/src/api/tests.rs`, `crates/crust-cli/src/tests.rs`, and `crates/crust-mcp/src/tests.rs` for `POST /v1/canvas/place`, `crust-cli canvas place`, and `canvas_place`.
- [x] Add `POST /v1/canvas/place` to `openapi/crust-api.yaml` and `crates/crust-app/src/api/` (`schema.rs`, `handlers.rs`, `place_imported_canvas` in `state/`).
- [x] Add `crust-cli canvas place` in `crates/crust-cli/` (CLI parser, headless `--file`, and live HTTP client).
- [x] Add `canvas_place` tool in `crates/crust-mcp/src/tools.rs` delegating via `crust-cli`.
- [x] Verify `scripts/in-container just check` passes.

## 3. Desktop GUI + WebAssembly UI TDD (`app-wasm`)
- [x] Write failing `PaintAppState` and `egui_kittest` tests in `crates/crust-app/` for `File -> Import / Place Image...`, Omni Bar command `File: Import / Place Image...`, `ActiveModal::PlaceImagePath` validation/error handling, `WebFileIntent::PlacePicker` + `place_png_bytes`, floating alpha-composited preview, `Enter`/click-outside (including surrounding viewport click for full-canvas imports)/tool-switch single-undo commit, and `Escape` cancel.
- [x] Implement `OmniCommand::PlaceImage` in `crates/crust-app/src/state/commands.rs`, `ActiveModal::PlaceImagePath` in `app.rs`/`state.rs`, and `WebFileIntent::PlacePicker` + `place_png_bytes` in `state/persistence.rs` & `web_io.rs`.
- [x] Verify `scripts/in-container just check` and `scripts/in-container just build-wasm` pass.

## 4. Docs & Auto-Wiki (`spec-architect`)
- [x] Document `Import / Place Image...` (vs `Open...`), `crust-cli canvas place`, `POST /v1/canvas/place`, and `canvas_place` in `README.md` and `scripts/build-wiki`.
- [x] Verify `scripts/test-build-wiki` passes.

## 5. E2E & Quality Gate Verification (`verifier`)
- [ ] Run `scripts/openspec validate --all --strict --no-interactive` and `scripts/check-spec-first cross-specs`.
- [ ] Run `scripts/in-container just gate` and confirm `gate: PASSED, every step ran`.
- [ ] Verify CLI, MCP, Desktop `egui_kittest`, and WASM bundle end-to-end.
