# Delta Specification: Release Observability

## ADDED Requirements

### Requirement: Strict HTTPS and Zero-Knowledge Web Privacy
`crust.lesserlasagna.com` SHALL enforce HTTPS-only serving (`http://` -> `https://` `301`/`308` redirect, HSTS, `upgrade-insecure-requests`), hardened security headers in `web/_headers` (`Content-Security-Policy` with `connect-src 'self'` and external `web/boot.js`, `Referrer-Policy: no-referrer`, `X-Content-Type-Options: nosniff`, `Permissions-Policy`), and strict zero-knowledge client-side isolation with zero server storage bindings, third-party URLs, cookies, or `wasm32` telemetry beacons.

#### Scenario: Deploy smoke verification enforces HTTPS redirect and security headers
- GIVEN a deployed bundle at `https://crust.lesserlasagna.com` or an insecure `http://` `--smoke-url`
- WHEN `scripts/deploy-web` validates the target URL and runs post-deploy smoke checks
- THEN non-HTTPS `--smoke-url` values are rejected before deployment, HTTP requests verify a permanent `301`/`308` `Location: https://` redirect, and HTTPS `/` responses verify `Strict-Transport-Security`, hardened `Content-Security-Policy`, `Referrer-Policy: no-referrer`, `X-Content-Type-Options: nosniff`, and `Permissions-Policy` alongside `/boot.js`, `/crust_app.js`, and `application/wasm`

#### Scenario: Zero-knowledge bundle contains no server persistence or third-party origins
- GIVEN `web/cloudflare.config.ts`, `web/index.html`, `web/boot.js`, and `crates/crust-app/Cargo.toml`
- WHEN pre-deploy bundle verification and `scripts/test-deploy-web` inspect them
- THEN `cloudflare.config.ts` declares zero server persistence bindings (`entrypoint`, `kv_namespaces`, `r2_buckets`, `d1_databases`), `index.html` and `boot.js` contain no external URLs or inline script bodies, and `sentry`/`ureq` network clients stay gated off `wasm32`
