# Tasks: Add Favicon to WebAssembly Bundle

## 1. Spec-First (`spec-architect`)
- [x] Author `openspec/changes/archive/2026-12-25-web-favicon/` (`proposal.md`, `design.md`, `tasks.md`, and delta `specs/paint-ui/spec.md` modifying `WebAssembly Browser Entry Point`).
- [x] Validate with `scripts/check-spec-first cross-specs`.

## 2. WebAssembly Bundle TDD (`app-wasm`)
- [ ] Add failing assertions in `scripts/test-deploy-web` requiring `favicon.ico` in `wasm-dist` and `<link rel="icon"` in `index.html`.
- [ ] Add `web/favicon.ico`, update `web/index.html` with `<link rel="icon" ... href="/favicon.ico" />`, and stage `favicon.ico` in `scripts/build-wasm`.
- [ ] Run `scripts/in-container just build-wasm` and `scripts/test-deploy-web`.

## 3. E2E & Quality Gate Verification (`verifier`)
- [ ] Run `scripts/check-spec-first cross-specs` and `scripts/check-spec-first pr-diff --base main --head HEAD`.
- [ ] Run `scripts/in-container just gate`, `scripts/test-deploy-web`, and confirm `gate: PASSED, every step ran`.
