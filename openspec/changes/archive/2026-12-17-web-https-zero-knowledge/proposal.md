# Proposal: Strict HTTPS and Zero-Knowledge Client-Side Web Privacy

## Why

GitHub issue `#94` requires `https://crust.lesserlasagna.com` to enforce strict HTTPS transport (`HTTP -> HTTPS` permanent redirects, TLS 1.2+/1.3, HSTS), hardened security response headers (`Content-Security-Policy`, `Referrer-Policy`, `X-Content-Type-Options`, `Permissions-Policy`), and verifiable zero-knowledge client-side isolation so user pixel data, PNG files, filenames, and editing activity never leave the user's browser.

## What Changes

- Extract inline bootstrap JS from `web/index.html` into external `web/boot.js` so `script-src 'self' 'wasm-unsafe-eval'` enforces zero inline scripts, and bundle `boot.js` in `scripts/build-wasm`.
- Harden `web/_headers` with HSTS, strict `Content-Security-Policy` (`default-src 'self'`, `connect-src 'self'`, `frame-ancestors 'none'`, `upgrade-insecure-requests`, `object-src 'none'`, `base-uri 'none'`, `form-action 'none'`), `Referrer-Policy: no-referrer`, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Resource-Policy: same-origin`, and restrictive `Permissions-Policy`.
- Extend `scripts/deploy-web` with pre-deploy static zero-knowledge verification (no server bindings in `web/cloudflare.config.ts`, no external origins or inline script bodies in HTML/JS) and post-deploy HTTP->HTTPS redirect + security header smoke checks, backed by offline tests in `scripts/test-deploy-web`.
- Document Cloudflare zone TLS hardening (`Full (strict)`, `Always Use HTTPS`, `TLS 1.2+`/`1.3`, HSTS) and zero-knowledge privacy guarantees in `docs/runbooks/operations.md`.

## Cross-Spec Impact

- `release-observability`: adds `Requirement: Strict HTTPS and Zero-Knowledge Web Privacy` and updates `## Surface Parity`.
- `paint-ui`: clarifies in `## Surface Parity` that WebAssembly executes 100% client-side over HTTPS with zero server persistence or `wasm32` telemetry beacons.
- `canvas-core`, `png-io`, `crust-api`, `crust-cli`, `crust-mcp`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`: unchanged.

## Surface Parity

- Desktop/Web GUI: desktop edits locally in native memory/files; WebAssembly on `crust.lesserlasagna.com` runs 100% client-side under HTTPS + strict CSP + HSTS with zero server storage or outbound user-data network calls.
- CLI/OpenAPI/MCP: `crust-cli`, `openapi/crust-api.yaml`, and `crust-mcp` operate locally on user files without web server deployment dependencies (`internal-only:` hosting hardening).
