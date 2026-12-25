# Tasks: Fix Edit -> Paste Menu Action on WebAssembly

## 1. Spec-First (`spec-architect`)
- [x] Author `openspec/changes/2026-12-25-wasm-edit-paste/` (`proposal.md`, `design.md`, `tasks.md`, and delta `specs/paint-ui/spec.md`).
- [x] Validate with `scripts/check-spec-first cross-specs`.

## 2. Core + CLI + OpenAPI + MCP Parity TDD (`core-cli-mcp`)
- [ ] Verify/add TDD parity tests for `crust-cli select copy` / `select paste`, `POST /v1/selection/copy` / `POST /v1/selection/paste`, and `crust-mcp` `selection_copy` / `selection_paste`.
- [ ] Verify `scripts/in-container just check` passes.

## 3. Desktop GUI + WebAssembly UI TDD (`app-wasm`)
- [ ] Write failing `PaintAppState` / `egui_kittest` / `web_clipboard` tests reproducing `Edit -> Paste` after `Edit -> Copy` (including stale `shortcut_paste_handled` and `navigator.clipboard.read()` unavailable/denied fallback to in-app clipboard).
- [ ] Fix `Edit -> Paste` / Omni Bar / `paste_web_selection` dispatch on `wasm32` in `crates/crust-app/`.
- [ ] Verify `scripts/in-container just check` and `scripts/in-container just build-wasm` pass.

## 4. E2E & Quality Gate Verification (`verifier`)
- [ ] Run `scripts/check-spec-first cross-specs` and `scripts/check-spec-first pr-diff --base main --head HEAD`.
- [ ] Run `scripts/in-container just gate` and confirm `gate: PASSED, every step ran`.
- [ ] Verify CLI, MCP, Desktop `egui_kittest`, and WASM bundle end-to-end.
