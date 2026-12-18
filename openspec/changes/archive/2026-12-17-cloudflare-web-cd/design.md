# Design: Cloudflare Workers Static Assets Deployment via cf CLI

## Overview

- Author `web/cloudflare.config.ts` as a dependency-free `export default { ... }` Cloudflare CLI config object without an `entrypoint` or `node_modules` dependency, declaring `worker.name = "crust-web"`, `worker.domains = ["crust.lesserlasagna.com"]`, `compatibilityDate = "2026-12-17"`, and `worker.observability` logs/traces. Keeping `cloudflare.config.ts` in `web/` isolates project config from the extracted asset directory passed as `cf deploy <bundle_dir>`.
- Author `web/_headers` with `Cache-Control: no-cache` on `/` and `/index.html`, `Cache-Control: public, max-age=300, must-revalidate` on `/*.js`, and `Content-Type: application/wasm` + `Cache-Control: public, max-age=300, must-revalidate` on `/*.wasm`, and include `_headers` in `scripts/build-wasm`.
- Implement `scripts/deploy-web`: verifies `SHA256SUMS` against `crust-web-wasm.tar.gz` in a `mktemp -d` staging dir before extraction, checks `CLOUDFLARE_API_TOKEN` (`--allow-unconfigured` emits `::notice::` and exits `0` on unconfigured automatic `release` runs; explicit invocations or partial settings fail loudly), invokes `cf deploy` (passing `--tag`, `--message`, or `--dry-run`), and runs bounded `curl` smoke checks verifying HTTP `200`, `<canvas id="crust-canvas">`, `/crust_app.js`, and `Content-Type: application/wasm` on `/crust_app_bg.wasm`.

## Cross-Spec Impact

- Extends `release-observability` while keeping `paint-ui`, `telemetry`, `crust-cli`, `crust-mcp`, and `crust-api` contracts unchanged.

## Surface Parity

- `internal-only:` CI/CD and Cloudflare Workers Static Assets configuration only; no canvas, CLI, OpenAPI, or MCP behavior changes.
