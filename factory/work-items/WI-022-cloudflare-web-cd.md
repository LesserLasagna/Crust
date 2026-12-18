# Work Item WI-022: Continuous WebAssembly Deployment to crust.lesserlasagna.com (#77)

- **Issue:** #77 (`feat(ci): continuously deploy Crust WebAssembly build to crust.lesserlasagna.com via Cloudflare`)
- **Stage:** `implement`
- **Owner:** LesserLasagna
- **Spec:** `openspec/changes/archive/2026-12-17-cloudflare-web-cd/` -> `openspec/specs/release-observability/spec.md`

## Acceptance Criteria

1. `web/cloudflare.config.ts` and `web/_headers` configure Cloudflare Workers Static Assets for `crust.lesserlasagna.com` via `cf` CLI (`scripts/build-wasm` includes `_headers` in `crust-web-wasm.tar.gz`).
2. `scripts/deploy-web` verifies `SHA256SUMS`, handles `--allow-unconfigured` vs required credentials cleanly, deploys via `cf deploy`, and runs post-deploy HTTP smoke checks (`/`, `/crust_app.js`, `/crust_app_bg.wasm` with `application/wasm`).
3. `scripts/test-deploy-web` passes offline, `.github/workflows/deploy-web.yml` wires automated release + manual dispatch deploys, `gate.yml`/`release.yml` execute `scripts/test-deploy-web`, and `docs/runbooks/operations.md` documents secrets and rollback.
