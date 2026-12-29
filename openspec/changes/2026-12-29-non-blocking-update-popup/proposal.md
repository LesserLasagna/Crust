# Proposal: Non-Blocking Update Available Popup (#206)

## Why

When a newer version of Crust is released, users who opt into automatic update checks currently receive either a blocking modal (`ActiveModal::CheckUpdates`) interrupting their canvas workflow or no persistent way to skip a specific release until a newer version ships. In addition, the update-notification preference is only exposed in the `Help` menu rather than also living in `Settings -> Privacy & Telemetry`.

## What Changes

- Add `skipped_update_version: Option<String>` (default `None`) to `UserPreferences` under `"updates"`, sanitized on load/save, omitted when `None` for backwards-compatible v1 JSON and `localStorage`, and persisted across desktop and `wasm32`.
- Add `PaintAppState` non-blocking update notification state (`update_popup: Option<UpdateNotification>`, session-only `dismissed_update_version`) and `SemVer`-aware version suppression (`versions_match_for_suppression`, suppressing equal or older versions and re-notifying on newer releases).
- Expose the shared `UserPreferences.auto_update` toggle in `Settings -> Privacy & Telemetry` (`"Notify when a new version is available"`) with a single source of truth alongside `Help -> Auto-Update` and clear platform privacy notes.
- Render a non-blocking update notification popup (`egui::Area`) in the bottom-right corner above the status bar (Milestone 2) with **Update Now** / **Reload to Update**, **Release Notes**, **Later**, and **Skip this version** actions, deferred during active drags, text entry, or blocking modals, and styled cleanly across all four themes.
- Out of scope: background polling on desktop when `auto_update` is `false`, any third-party network request on `wasm32`, OS-native toast notification daemons, or automatic silent restarts without user confirmation.

## Affected Crates and Assets

- `crates/crust-app`: `preferences.rs`, `updates.rs`, `state.rs`, `state/updates.rs`, `state/settings.rs`, `app/settings.rs`, and (in Milestone 2) `app/help.rs`, `app.rs`, `web.rs`.
- No changes to `crates/crust-core`, `crates/crust-cli`, `crates/crust-mcp`, `openapi/crust-api.yaml`, `Cargo.toml`, `Cargo.lock`, or `deny.toml`.

## Cross-Spec Impact

- `paint-ui` (`openspec/specs/paint-ui/spec.md`) and `2026-12-28-auto-update-verified-flow`: extends update checking and `UserPreferences` with `skipped_update_version`, `Settings -> Privacy & Telemetry` toggle parity with `Help -> Auto-Update`, and non-blocking popup behavior while preserving `ConfirmUnsaved` guards, zero desktop startup requests when `auto_update` is `false`, and `wasm32` `connect-src 'self'` same-origin `/version.json` isolation.
- `telemetry` (`openspec/specs/telemetry/spec.md`): unaffected; cross-instance telemetry revocation guards remain enforced on every preferences write (including `skip_update_popup_version`, `clear_skipped_update_version`, and `confirm_settings`).
- `release-observability`, `canvas-core`, `png-io`, `quality-gate`, `factory-pipeline`, `error-insight`, `alerting`, `product-analytics`, `code-review`, `crust-api`, `crust-cli`, `crust-mcp`: unaffected.

## Surface Parity

- Desktop GUI (`crust-app`): interactive non-blocking bottom-right update popup (when `auto_update` is opted in and a newer release is found), `Skip this version` persisted to `preferences.json`, `Later` session dismissal, `Settings -> Privacy & Telemetry` toggle sharing `UserPreferences.auto_update`, and zero startup network calls when `auto_update` is `false`.
- WebAssembly (`wasm32`): same non-blocking popup triggered by same-origin `/version.json` check (`mode: "same-origin"`, `redirect: "error"`, `connect-src 'self'`, zero third-party requests, zero cookies) on startup and bounded focus-return cooldown (`300s`), `Skip this version` persisted in `localStorage` (`crust.preferences.v1`), and `Settings -> Privacy & Telemetry` toggle.
- CLI / OpenAPI / MCP: `gui-only:` the interactive non-blocking update popup, session dismissal, persisted skip-version UI, and Settings privacy checkbox apply only to GUI ergonomics; CLI (`crust-cli update check --json`), OpenAPI (`GET /v1/updates/check`), and MCP (`crust_check_updates`) remain strictly on-demand with zero background polling.
