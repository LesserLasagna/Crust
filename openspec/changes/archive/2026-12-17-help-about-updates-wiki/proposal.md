# Proposal: Help Menu, About Dialog, On-Demand Update Check, and Wiki Link

## Why

GitHub issue `#88` completes user discovery and support workflows built on top of continuous GitHub Releases (`#76`) and the automated GitHub Wiki pipeline (`#87`): users need in-app access to version/license metadata (`About Crust`), explicit on-demand update checking (`Check for Updates...`), and one-click documentation access (`Wiki / Documentation` at `https://github.com/LesserLasagna/Crust/wiki`), without violating Crust's strict offline-first startup or `wasm32` zero-knowledge privacy guarantees.

## What Changes

- Add a top-level `Help` menu in `crates/crust-app` (`app/chrome.rs` + `app/help.rs`) with `About Crust`, `Check for Updates...`, and `Wiki / Documentation`.
- Add pure-Rust metadata, SemVer 2.0.0 parsing/comparison, release JSON parsing with URL sanitization, and a non-blocking desktop `ureq` worker thread (`crates/crust-app/src/updates.rs`), plus `ActiveModal::About` and `ActiveModal::CheckUpdates` (`crates/crust-app/src/state.rs`).
- Gate `Check for Updates...` on `wasm32` to `UpdateCheckState::WebManaged` so zero browser HTTP calls occur and `web/_headers` retains strict `connect-src 'self'`.
- Extend `openapi/crust-api.yaml` (`/v1/meta`, `/v1/updates/check`) and `openspec/specs/{paint-ui,crust-api,crust-cli,crust-mcp}/spec.md` for full dual-surface parity.

## Cross-Spec Impact

- `paint-ui`: adds `Help` menu, `About` and `CheckUpdates` modal workflows, and strict `wasm32` zero-network privacy guarantees.
- `crust-api`: adds `GET /v1/meta` (`AppMetadataResponse`) and `GET /v1/updates/check` (`UpdateCheckResponse`) to `openapi/crust-api.yaml`.
- `crust-cli`: adds `crust-cli version` and `crust-cli update check --json` commands.
- `crust-mcp`: adds `crust_get_meta` and `crust_check_updates` delegating to `crust-cli --json`.
- `release-observability`, `canvas-core`, `png-io`, and all other specs: unchanged (`web/_headers` `connect-src 'self'` preserved untouched).

## Surface Parity

- Desktop/Web GUI: `crust-app` implements `Help -> About Crust`, `Help -> Check for Updates...` (explicit desktop worker vs `wasm32` `WebManaged` zero-network reload notice), and `Help -> Wiki / Documentation` (native desktop OS opener + browser tab).
- CLI/OpenAPI/MCP: `openapi/crust-api.yaml` (`GET /v1/meta`, `GET /v1/updates/check`), `crust-cli` (`version`, `update check --json`), and `crust-mcp` (`crust_get_meta`, `crust_check_updates`) specify the forward contract matching `#88`; runnable `crust-api`, `crust-cli`, and `crust-mcp` workspace crates are tracked in `#74` and `#75`.
