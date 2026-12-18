# Design: HTTPS Transport & Zero-Knowledge Client-Side Privacy

## Overview

- Move `web/index.html`'s inline `<script type="module">` into `web/boot.js` (`<script type="module" src="./boot.js">`) so `Content-Security-Policy` avoids `'unsafe-inline'` for `script-src` while allowing `'wasm-unsafe-eval'` for WebAssembly instantiation and `connect-src 'self'` solely for `wasm-bindgen`'s local `fetch('./crust_app_bg.wasm')`.
- Declare global security headers on `/*` in `web/_headers` while preserving cache and `application/wasm` MIME rules on `/`, `/index.html`, `/*.js`, and `/*.wasm`.
- Enforce both transport security (`https://` `--smoke-url` validation, HTTP `301`/`308` redirect check, HSTS + CSP + `Referrer-Policy` + `X-Content-Type-Options` + `Permissions-Policy` assertions) and static zero-knowledge invariants (no Worker `entrypoint` or `kv_namespaces`/`r2_buckets`/`d1_databases` bindings in `web/cloudflare.config.ts`, no external `http://`/`https://` URLs or inline script bodies in HTML/JS) directly in `scripts/deploy-web` and `scripts/test-deploy-web`.

## Cross-Spec Impact

- Extends `release-observability` and `paint-ui` `## Surface Parity`; leaves CLI, OpenAPI, MCP, and canvas core untouched.

## Surface Parity

- Desktop local privacy matches WebAssembly client-side zero-knowledge privacy over HTTPS (`internal-only:` Cloudflare headers, boot script split, deploy smoke checks, and operations runbook).
