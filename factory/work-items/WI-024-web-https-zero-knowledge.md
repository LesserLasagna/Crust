# Work Item WI-024: Enforce HTTPS and Zero-Knowledge Web Privacy (#94)

- **Issue:** #94 (`feat(web): enforce HTTPS and zero-knowledge client-side privacy on crust.lesserlasagna.com`)
- **Stage:** `done`
- **Owner:** LesserLasagna
- **Spec:** `openspec/changes/archive/2026-12-17-web-https-zero-knowledge/` -> `openspec/specs/release-observability/spec.md`, `openspec/specs/paint-ui/spec.md`

## Acceptance Criteria

1. `web/boot.js` replaces inline `<script>` in `web/index.html`, `web/_headers` sets strict HSTS, CSP (`default-src 'self'`, `script-src 'self' 'wasm-unsafe-eval'`, `connect-src 'self'`, `frame-ancestors 'none'`, `upgrade-insecure-requests`), `Referrer-Policy: no-referrer`, `X-Content-Type-Options: nosniff`, and `Permissions-Policy`, and `scripts/build-wasm` packages `boot.js`.
2. `scripts/deploy-web` validates HTTPS `--smoke-url`, static zero-knowledge bundle/config rules, HTTP->HTTPS `301`/`308` redirect, and required security headers; `scripts/test-deploy-web` verifies all paths offline.
3. `docs/runbooks/operations.md` documents TLS hardening & zero-knowledge privacy; OpenSpec validation, `just build-wasm`, and full `just gate` pass cleanly.
