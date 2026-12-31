# Proposal: Auto-Update Option and Verified In-App Update Flow (#223)

## Why

`Help -> Check for Updates...` currently only opens the GitHub Releases webpage on desktop and tells browser users to reload manually. Users have no persisted `Auto-Update` toggle in the `Help` menu and no verified in-app `Update Now` / `Reload to Update` flow guarded against unsaved canvas edits.

## What Changes

- Add `auto_update: bool` (default `false`) to `UserPreferences` under `"updates": { "auto_update": <bool> }`, persisted across desktop JSON and `wasm32` `localStorage`.
- Add an **Auto-Update** toggle in the `Help` menu (`crates/crust-app/src/app/help.rs`) that saves immediately on change; desktop makes zero startup network calls unless `auto_update` is `true`.
- Add verified desktop self-update (`crates/crust-app/src/updates.rs`) enforcing canonical HTTPS `github.com/LesserLasagna/Crust/releases` URLs, `SHA256SUMS` verification before extraction, bounded download/extract sizes and timeouts, read-only/package-manager install path detection with clear fallback messaging, atomic binary replacement with rollback, and `ConfirmUnsaved`-guarded restart (`PendingAction::RestartForUpdate`).
- Add `wasm32` same-origin `/version.json` checking (`connect-src 'self'`, zero third-party calls) and a `ConfirmUnsaved`-guarded **Reload to Update** action (`PendingAction::ReloadForUpdate`) in `Check for Updates...`.

## Cross-Spec Impact

- `paint-ui`: adds `Help -> Auto-Update` preference persistence, verified desktop `Update Now` + `ConfirmUnsaved` restart, and `wasm32` same-origin `/version.json` + `ConfirmUnsaved` reload.
- `crust-cli`, `crust-api`, `crust-mcp`: existing on-demand update check contracts (`crust-cli update check --json`, `GET /v1/updates/check`, `crust_check_updates`) remain unchanged.
- `release-observability`, `canvas-core`, `png-io`, `quality-gate`, `factory-pipeline`, `error-insight`, `alerting`, `product-analytics`, `code-review`, `telemetry`: unaffected; `/version.json` format and `release_version()` are unchanged, and `wasm32` keeps zero outbound third-party requests.

## Surface Parity

- Desktop GUI: adds `Help -> Auto-Update` toggle, `Update Now` verified self-update in `Check for Updates...`, read-only install fallback, and `ConfirmUnsaved`-guarded restart.
- WebAssembly: adds `Help -> Auto-Update` toggle (`localStorage`), same-origin `/version.json` check (`connect-src 'self'`), and `ConfirmUnsaved`-guarded `Reload to Update`.
- CLI/OpenAPI/MCP: `gui-only:` interactive `Help` menu toggle, `Update Now` / `Reload to Update` modal actions, and `ConfirmUnsaved` restart/reload orchestration; `desktop-only:` native binary self-replacement; CLI/OpenAPI/MCP retain `crust-cli update check --json`, `GET /v1/updates/check`, and `crust_check_updates`.
