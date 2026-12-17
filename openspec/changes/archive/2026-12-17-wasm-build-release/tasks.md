# Tasks: WebAssembly Build and Dual-Output Release

- [x] Bump pinned `rust-devcontainer` kit to `v0.2.0` (`wasm32-unknown-unknown` + `wasm-bindgen 0.2.130`)
- [x] Update OpenSpec specs (`paint-ui`, `release-observability`) and `WI-021`
- [x] Add target-gated `wasm32` dependencies, gate native-only APIs in `crust-app`, and add `src/web.rs` + `web/index.html`
- [x] Add `scripts/build-wasm`, `just build-wasm`, dual-output packaging in `.github/workflows/release.yml`, and `docs/runbooks/operations.md` updates
- [x] Pass `scripts/in-container just gate`, `wasm32` clippy, `scripts/build-wasm`, `cargo deny`, and `scripts/openspec validate --all --strict --no-interactive`
