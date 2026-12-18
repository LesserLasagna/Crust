# Proposal: Continuous WebAssembly Deployment to crust.lesserlasagna.com

## Why

GitHub issue `#77` requires every published Crust release containing `crust-web-wasm.tar.gz` (from `#53` and `#76`) to deploy automatically to Cloudflare Workers Static Assets at `https://crust.lesserlasagna.com` using the official `cf` CLI (`cloudflare.config.ts`), with explicit cache/`application/wasm` headers, post-deploy smoke checks, and secrets kept strictly out of the repository and logs.

## What Changes

- Add `web/cloudflare.config.ts` (dependency-free `export default { ... }` Cloudflare CLI config, worker name `crust-web`, custom domain `crust.lesserlasagna.com`, Workers observability logs and traces enabled) and `web/_headers` (`no-cache` for HTML, short revalidation for JS/WASM, explicit `Content-Type: application/wasm` for `.wasm`).
- Update `scripts/build-wasm` so `web/_headers` is included and verified in the packaged WebAssembly bundle.
- Add `scripts/deploy-web` (SHA-256 verification of `crust-web-wasm.tar.gz` via `SHA256SUMS`, `cf deploy` static-asset deployment, `--allow-unconfigured` guard, `--dry-run` passthrough, and post-deploy `curl` smoke checks) and offline stub tests in `scripts/test-deploy-web` (`just test-deploy-web`).
- Add `.github/workflows/deploy-web.yml` (triggered on `release: [published]`, `workflow_dispatch`, and PRs touching Cloudflare deployment assets), wire `scripts/test-deploy-web` into `gate.yml` / `release.yml`, and document Cloudflare secrets, provisioning, and rollback in `docs/runbooks/operations.md`.

## Out of Scope

- Browser file upload/download dialogs replacing local paths (`#86`).
- Strict HTTPS redirects, HSTS, and Content-Security-Policy hardening (`#94`).

## Cross-Spec Impact

- `release-observability`: adds `Requirement: Continuous Deployment of WebAssembly Build to Cloudflare` covering `scripts/deploy-web`, `web/cloudflare.config.ts`, `web/_headers` bundling in `scripts/build-wasm`, and `.github/workflows/deploy-web.yml`.
- `paint-ui`, `canvas-core`, `png-io`, `crust-api`, `crust-cli`, `crust-mcp`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`: unchanged.

## Surface Parity

- `internal-only:` configures Cloudflare hosting, custom domain routing (`crust.lesserlasagna.com`), and CI/CD deployment automation of `crust-web-wasm.tar.gz` built in `#53`, without altering desktop GUI (`crust-app`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`) commands.
