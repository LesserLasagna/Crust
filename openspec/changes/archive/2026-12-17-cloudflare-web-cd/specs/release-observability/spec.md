# Delta Specification: Release Observability

## ADDED Requirements

### Requirement: Continuous Deployment of WebAssembly Build to Cloudflare
Publishing a release SHALL verify `SHA256SUMS`, deploy `crust-web-wasm.tar.gz` (with `web/_headers`) to `https://crust.lesserlasagna.com` via `cf deploy` and `web/cloudflare.config.ts`, and verify `/`, `/crust_app.js`, and `application/wasm` `/crust_app_bg.wasm`. Automatic runs without `CLOUDFLARE_API_TOKEN` SHALL skip cleanly with a notice when allowed; manual dispatch or partial config MUST fail loudly.

#### Scenario: Published release verifies checksums, deploys via cf, and passes smoke checks
- GIVEN a published release containing `crust-web-wasm.tar.gz` and `SHA256SUMS` plus valid Cloudflare credentials
- WHEN `scripts/deploy-web --release <tag>` runs
- THEN it verifies `SHA256SUMS` before extraction, ensures `_headers` is present, invokes `cf deploy` against `web/cloudflare.config.ts`, and verifies HTTP `200` with `<canvas id="crust-canvas">`, `/crust_app.js`, and `application/wasm` on `/crust_app_bg.wasm`

#### Scenario: Unconfigured Cloudflare credentials skip cleanly only when allowed
- GIVEN no `CLOUDFLARE_API_TOKEN` is set
- WHEN `scripts/deploy-web` runs with `--allow-unconfigured` vs without it
- THEN with `--allow-unconfigured` it emits a notice and exits `0` without calling `cf`, while without `--allow-unconfigured` (or when account/target settings are partial) it exits non-zero

#### Scenario: WebAssembly build bundles Cloudflare cache and MIME headers
- GIVEN `web/_headers` defining `index.html`, `.js`, and `application/wasm` `.wasm` headers
- WHEN `scripts/build-wasm` packages the bundle
- THEN `_headers` is included and verified alongside `index.html`, `crust_app.js`, and `crust_app_bg.wasm`
