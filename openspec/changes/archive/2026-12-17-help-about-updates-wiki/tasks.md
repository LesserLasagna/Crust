# Tasks: Help Menu, About Dialog, On-Demand Update Check, and Wiki Link (#88)

- [x] Author OpenSpec updates across `openspec/specs/{paint-ui,crust-api,crust-cli,crust-mcp}/spec.md`, `openapi/crust-api.yaml`, `openspec/changes/archive/2026-12-17-help-about-updates-wiki/`, and `factory/work-items/WI-026-help-about-updates-wiki.md`.
- [x] Implement `crates/crust-app/src/updates.rs` (metadata, SemVer parser, JSON parser + URL allowlist, desktop `ureq` worker) with unit & local-TCP tests.
- [x] Wire `Help` menu, `About Crust` modal, `Check for Updates...` non-blocking flow, and `Wiki / Documentation` action in `crates/crust-app/src/{state.rs,app.rs,app/chrome.rs,app/help.rs,lib.rs}` and add headless GUI tests.
- [x] Verify OpenSpec validation, `just check`, `just build-wasm`, `scripts/test-deploy-web`, and full `just gate`, then complete independent review and PR merge.
