# Proposal: Add Favicon to WebAssembly Bundle

## Why

GitHub issue `#193` reports that loading the WebAssembly app (`web/index.html`) triggers a `404 (Not Found)` console error for `/favicon.ico` because no favicon asset or `<link rel="icon">` is included in the static web bundle.

## What Changes

- **`web/` & `scripts/build-wasm` (`paint-ui`)**:
  - Add `web/favicon.ico` (a lightweight Nocturne Forge pixel-paint icon) and `<link rel="icon" href="/favicon.ico" />` in `web/index.html`.
  - Copy `web/favicon.ico` into the `wasm-dist` output directory in `scripts/build-wasm` (and ensure `web/_headers` allows caching/serving cleanly if needed).
  - Add TDD assertions in `scripts/test-deploy-web` verifying `favicon.ico` exists in `wasm-dist` and `<link rel="icon"` is present in `wasm-dist/index.html`.

Out of scope: changing Desktop window icons or modifying `crust-core` / `crust-cli` / `openapi/crust-api.yaml` / `crust-mcp`.

## Cross-Spec Impact

- `paint-ui`: modifies `WebAssembly Browser Entry Point` (retaining all existing scenarios) to include `favicon.ico` and `<link rel="icon">` in `web/index.html` and `scripts/build-wasm` output.
- All other specs (`canvas-core`, `png-io`, `crust-cli`, `crust-api`, `crust-mcp`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- `web-only:` browser static bundle favicon (`web/favicon.ico`, `web/index.html`, `scripts/build-wasm`); native Desktop uses OS window chrome and `crust-cli` / `crust-api` / `crust-mcp` have no browser favicon.
