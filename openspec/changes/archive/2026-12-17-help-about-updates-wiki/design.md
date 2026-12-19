# Design: Help Menu, About Dialog, On-Demand Update Check, and Wiki Link

## Overview

- Isolate metadata constants, pure SemVer 2.0.0 parsing/ordering, GitHub Releases JSON parsing, URL validation, and the desktop `ureq` background fetch into `crates/crust-app/src/updates.rs` so core logic stays 100% unit-testable with zero external network calls (using `std::net::TcpListener` offline in tests).
- Add `ActiveModal::About` and `ActiveModal::CheckUpdates` to `PaintAppState` alongside a `Render` module `crates/crust-app/src/app/help.rs`, keeping `app.rs` and `chrome.rs` compact and ensuring `Escape` / `Close` dismiss modals without losing canvas state.
- Run desktop HTTP queries **only** when the user clicks `Help -> Check for Updates...` (deduplicating while in-flight via `Option<mpsc::Receiver<UpdateCheckState>>` on `PaintApp`), reading at most 64 KiB with a 5s global timeout and calling `ctx.request_repaint()`.
- Preserve `wasm32` zero-knowledge privacy (`connect-src 'self'` in `web/_headers`): on `wasm32`, `Check for Updates...` emits `UpdateCheckState::WebManaged` informing the user that `https://crust.lesserlasagna.com` updates automatically on reload and offers a user-initiated `Open Releases` tab navigation.

## Cross-Spec Impact

- Coordinates `paint-ui`, `crust-api`, `crust-cli`, `crust-mcp`, and `openapi/crust-api.yaml` while preserving `release-observability` TLS/CSP invariants intact.

## Surface Parity

- GUI (`Help -> About Crust`, `Help -> Check for Updates...`, `Help -> Wiki / Documentation`) maps 1-to-1 to OpenAPI (`GET /v1/meta`, `GET /v1/updates/check`), CLI (`crust-cli version`, `crust-cli update check --json`), and MCP (`crust_get_meta`, `crust_check_updates`).
