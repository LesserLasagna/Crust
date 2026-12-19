# Tasks: Enforce HTTPS and Zero-Knowledge Web Privacy (#94)

- [x] Author OpenSpec updates in `openspec/specs/release-observability/spec.md`, `openspec/specs/paint-ui/spec.md`, `openspec/changes/archive/2026-12-17-web-https-zero-knowledge/`, and `factory/work-items/WI-024-web-https-zero-knowledge.md`.
- [x] Move inline module script to `web/boot.js`, update `web/index.html`, harden `web/_headers`, and package `boot.js` in `scripts/build-wasm`.
- [x] Add HTTPS redirect, security header, and zero-knowledge checks in `scripts/deploy-web` and offline stub tests in `scripts/test-deploy-web`, plus update `docs/runbooks/operations.md`.
- [x] Verify `scripts/test-deploy-web`, `just build-wasm`, OpenSpec validation, full `just gate`, independent review, and merge/close Issue `#94`.
