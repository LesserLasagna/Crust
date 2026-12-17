# Proposal: WebAssembly Build and Dual-Output Release

## Why

GitHub issue `#53` asks for Crust to compile to WebAssembly (`wasm32-unknown-unknown`) and publish a ready-to-host browser bundle (`crust-web-wasm.tar.gz`) alongside the Linux desktop archive (`crust-linux-x86_64.tar.gz`) on every release, laying the foundation for Cloudflare deployment (`#77`) and browser file Open/Save (`#86`).

## What Changes

- Bump the pinned `rust-devcontainer` kit image to `v0.2.0` (`wasm32-unknown-unknown` target + pinned `wasm-bindgen 0.2.130`) and record `targets = ["wasm32-unknown-unknown"]` in `rust-toolchain.toml`.
- Add `cdylib` + `rlib` library target to `crates/crust-app`, target-gate desktop-only dependencies (`arboard`, `sentry`, `ureq`, `tracing-subscriber`, `uuid`, `eframe` `x11`/`wayland`), and add `wasm32` dependencies (`wasm-bindgen`, `wasm-bindgen-futures`, `web-sys`).
- Add `crates/crust-app/src/web.rs` exporting `start_crust(canvas_id: &str)` and `web/index.html` hosting `<canvas id="crust-canvas">`.
- Add `scripts/build-wasm` and `just build-wasm`, and update `.github/workflows/release.yml` + `docs/runbooks/operations.md` so every release produces both `crust-linux-x86_64.tar.gz` and `crust-web-wasm.tar.gz` plus combined `SHA256SUMS`.

## Out of Scope

- Browser file picker / File System Access API / Blob download replacement for local paths (tracked by `#86`).
- Automated Cloudflare deployment to `crust.lesserlasagna.com` (tracked by `#77`).

## Cross-Spec Impact

- `paint-ui`: updates `## Surface Parity` for WebAssembly browser support and adds `Requirement: WebAssembly Browser Entry Point`.
- `release-observability`: updates `Requirement: Continuous Deployment on Main` so every release builds and attaches both `crust-linux-x86_64.tar.gz` and `crust-web-wasm.tar.gz` plus combined `SHA256SUMS`.
- `telemetry`: desktop Sentry/PostHog pipeline remains native-only (`#[cfg(not(target_arch = "wasm32"))]`); `wasm32` provides a zero-network `telemetry::record` no-op stub.
- `canvas-core`, `png-io`, `crust-api`, `crust-cli`, `crust-mcp`, `alerting`, `error-insight`, `product-analytics`, `code-review`, `factory-pipeline`: unchanged on native; `crust-core` compiles cleanly on `wasm32` as-is.

## Surface Parity

- Desktop/Web GUI: `crust-app` targets both native desktop (`x11`/`wayland`) and browser WebAssembly (`wasm32-unknown-unknown` via `eframe::WebRunner`) sharing `PaintApp` and `PaintAppState`.
- CLI/OpenAPI/MCP: `crust-cli`, `openapi/crust-api.yaml`, and `crust-mcp` remain native-only binaries without browser target exposure.
