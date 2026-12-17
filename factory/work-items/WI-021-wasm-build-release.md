# WI-021: WebAssembly Build and Dual-Output Release Artifact

- **Status**: `done`
- **GitHub Issue**: `#53` (`feat: support WebAssembly build and release artifact`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-17-wasm-build-release/`](../../openspec/changes/archive/2026-12-17-wasm-build-release/proposal.md); requirements synced into [`openspec/specs/paint-ui/spec.md`](../../openspec/specs/paint-ui/spec.md) and [`openspec/specs/release-observability/spec.md`](../../openspec/specs/release-observability/spec.md)
- **Area**: `crates/crust-app/`, `web/`, `.github/workflows/`, `scripts/`
- **Target Branch**: `feat/issue-53-wasm-build-release`

## Scope
Compile `crust-app` to `wasm32-unknown-unknown` with `src/web.rs` (`start_crust`) + `web/index.html`, package via `scripts/build-wasm` (`index.html`, `crust_app.js`, `crust_app_bg.wasm`), and update `.github/workflows/release.yml` to publish two outputs (`crust-linux-x86_64.tar.gz` and `crust-web-wasm.tar.gz`) plus combined `SHA256SUMS`.

## Acceptance Criteria
- [x] Pinned devcontainer `v0.2.0` carries `wasm32-unknown-unknown` and `wasm-bindgen 0.2.130`.
- [x] `crust-app` compiles cleanly for `wasm32-unknown-unknown` under `-D warnings` and produces a runnable bundle (`index.html`, `crust_app.js`, `crust_app_bg.wasm`).
- [x] `.github/workflows/release.yml` attaches `crust-linux-x86_64.tar.gz`, `crust-web-wasm.tar.gz`, and combined `SHA256SUMS` to every release.
- [x] `scripts/openspec validate --all --strict --no-interactive`, `scripts/check-spec-first`, and `scripts/in-container just gate` pass cleanly.
