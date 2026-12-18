# Work Item WI-026: Help Menu, About Dialog, On-Demand Update Check, and Wiki Link (#88)

- **Issue:** #88 (`feat(ui): add Help menu with About dialog, Check for Updates, and Wiki link`)
- **Stage:** `done`
- **Owner:** LesserLasagna
- **Spec:** `openspec/changes/archive/2026-12-17-help-about-updates-wiki/` -> `openspec/specs/{paint-ui,crust-api,crust-cli,crust-mcp}/spec.md`

## Acceptance Criteria

1. `crust-app` exposes a top-level `Help` menu (`About Crust`, `Check for Updates...`, `Wiki / Documentation`) across desktop and WebAssembly.
2. `Help -> About Crust` displays running version (`CRUST_RELEASE_TAG` / `CARGO_PKG_VERSION`), OS/architecture target, MIT license, and clickable Repository, Releases, and Wiki (`https://github.com/LesserLasagna/Crust/wiki`) links via native desktop browser launch and browser tabs.
3. `Help -> Check for Updates...` executes strictly on explicit user click (never startup/background polling), checks `https://api.github.com/repos/LesserLasagna/Crust/releases/latest` non-blockingly on desktop via SemVer comparison, preserves open document dialogs and unplaced text drafts, and preserves strict `wasm32` zero-knowledge privacy (`connect-src 'self'`, reload notice without browser fetch).
4. Dual-surface parity is specified spec-first across `openapi/crust-api.yaml` (`/v1/meta`, `/v1/updates/check`), `crust-cli` (`version`, `update check --json`), and `crust-mcp` (`crust_get_meta`, `crust_check_updates`); runnable `crust-api`, `crust-cli`, and `crust-mcp` workspace crates are tracked separately in `#74` and `#75`.
