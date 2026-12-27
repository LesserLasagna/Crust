# Tasks: Fallback `session.json` Path When `XDG_RUNTIME_DIR` Is Unset

## 1. Spec-First (`spec-architect`)
- [x] Author `openspec/changes/archive/2026-12-25-session-runtime-fallback/` (`proposal.md`, `design.md`, `tasks.md`, and delta `specs/`).
- [x] Validate with `scripts/check-spec-first cross-specs`.

## 2. Core + CLI + OpenAPI + MCP TDD (`core-cli-mcp`)
- [ ] Write failing tests in `crates/crust-app/src/api/tests.rs`, `crates/crust-cli/src/tests.rs`, and `crates/crust-mcp/src/tests.rs` for `XDG_RUNTIME_DIR` unset fallback (`/tmp/crust-runtime-<uid>/crust/session.json`, `0700`/`0600` permissions, symlink/ownership rejection, and auto-discovery).
- [ ] Implement `/tmp/crust-runtime-<uid>` fallback (via `/proc/self` UID, zero `unsafe`) in `crates/crust-app/src/api/mod.rs` and `crates/crust-cli/src/live.rs`.
- [ ] Verify `scripts/in-container just check` passes.

## 3. Desktop + WASM Build Check (`app-wasm`)
- [ ] Verify `crust-app` compiles cleanly for both Desktop and `wasm32` (`scripts/in-container just check` and `scripts/in-container just build-wasm`).

## 4. E2E & Quality Gate Verification (`verifier`)
- [ ] Run `scripts/check-spec-first cross-specs` and `scripts/check-spec-first pr-diff --base main --head HEAD`.
- [ ] Run `scripts/in-container just gate` and confirm `gate: PASSED, every step ran`.
- [ ] Verify E2E session discovery with `XDG_RUNTIME_DIR` unset across `crust-app` / `crust-cli` / `crust-mcp`.
