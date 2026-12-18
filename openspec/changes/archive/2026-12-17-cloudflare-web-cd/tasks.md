# Tasks: Continuous WebAssembly Deployment to Cloudflare (#77)

- [x] Author OpenSpec delta, archived change, and work item `WI-022-cloudflare-web-cd.md`
- [x] Add `web/cloudflare.config.ts` (dependency-free `cf` CLI config) and `web/_headers`, and bundle `_headers` in `scripts/build-wasm`
- [x] Implement `scripts/deploy-web` and offline stub tests `scripts/test-deploy-web` (`just test-deploy-web`)
- [x] Add `.github/workflows/deploy-web.yml`, run `scripts/test-deploy-web` in `gate.yml`/`release.yml`, and document operations in `docs/runbooks/operations.md`
- [x] Pass `just test-deploy-web`, `openspec validate --all --strict --no-interactive`, `just build-wasm`, and `just gate`
