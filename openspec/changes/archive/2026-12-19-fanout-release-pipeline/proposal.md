## Why

Crust's release pipeline currently runs as a single monolithic job in `.github/workflows/release.yml` that builds only the `crust` desktop binary and the WebAssembly bundle sequentially, omits `crust-cli` and `crust-mcp` from the native release archive, duplicates version resolution logic across crates (with `crust-mcp` and Sentry telemetry ignoring `CRUST_RELEASE_TAG`), duplicates Cloudflare deploy steps across `release.yml` and `deploy-web.yml`, does not stamp or verify `version.json` in the WebAssembly bundle or live site, and lacks a headless browser smoke test for the shipped WASM output or a `wasm-bindgen` lockfile check in `scripts/preflight.sh`.

## What Changes

- Add `crust_core::version::release_version()` as the single source of truth for release version strings (`CRUST_RELEASE_TAG` stripped of leading `v`/`V`, fallback `CARGO_PKG_VERSION`), wired into:
  - `crust` (`-V`/`--version`, `Help -> About Crust` metadata, and Sentry telemetry `crust@<version>`),
  - `crust-cli` (`-V`/`--version` and `version --json`),
  - `crust-mcp` (`-V`/`--version` and MCP `initialize` `serverInfo.version`).
- Refactor `.github/workflows/release.yml` into a fan-out / fan-in DAG:
  - `prepare`: resolves one commit SHA, computes one `scripts/release-meta` tag/mode, runs `just gate`, OpenSpec checks, and offline script tests.
  - `build-native` (parallel): builds and packages `crust`, `crust-cli`, and `crust-mcp` together with `CRUST_RELEASE_TAG` into `crust-linux-x86_64.tar.gz`, and asserts each binary's `--version` output matches the resolved release tag.
  - `build-wasm` (parallel): runs `scripts/build-wasm`, stamps `version.json` (`tag`, `version`, `sha`), runs the headless Playwright E2E smoke test `scripts/e2e-wasm-smoke.mjs` (zero console/page errors, visible `#crust-canvas`, valid `/version.json`, and zero outbound non-loopback requests), and packages `crust-web-wasm.tar.gz`.
  - `publish-release`: downloads both build artifacts, merges them under a single `SHA256SUMS`, generates release notes, and publishes (or drafts) the GitHub Release idempotently.
  - `deploy-web` (parallel post-publish): invokes `.github/workflows/deploy-web.yml` as a reusable `workflow_call`, verifying bundle integrity and live `https://crust.run/version.json` tag match.
  - `announce` (parallel post-publish): runs `scripts/release-notify` for Sentry release `crust@<version>` and webhook announcement.
- Refactor `.github/workflows/deploy-web.yml` to expose `workflow_call` so `release.yml` reuses the single deploy implementation instead of duplicating Node/Cloudflare CLI setup and `scripts/deploy-web` invocation.
- Update `scripts/deploy-web` to validate `version.json` inside the bundle (when present or required by release builds) and verify that live `${SMOKE_URL}/version.json` matches the expected release tag.
- Keep `rust-devcontainer` as a single unified image; add an optional `profiles: [e2e]` Playwright sidecar service in `.devcontainer/compose.yaml` mounting `/reports/wasm-dist` read-only for local/CI headless browser smoke runs.
- Extend `scripts/preflight.sh` to verify that the installed `wasm-bindgen` CLI version matches `Cargo.lock`.

## Capabilities

### Modified Capabilities

- `release-observability`: Fan-out/fan-in 2-output release DAG, shared `crust_core::version` contract, `version.json` stamping and live smoke verification, `workflow_call` reuse, Playwright E2E smoke/sidecar, and `wasm-bindgen` preflight check.
- `crust-cli`: `-V`/`--version` parity backed by `crust_core::version::release_version()`.
- `crust-mcp`: `-V`/`--version` and MCP `initialize` `serverInfo.version` parity backed by `crust_core::version::release_version()`.

### New Requirements in Existing Capabilities

- `canvas-core`: Adds `crust_core::version::release_version()` helper (`Shared Release Version Resolution`).

## Impact

- Rust crates: `crates/crust-core/src/version.rs` (+ `lib.rs` export), `crates/crust-app/src/{main.rs,updates.rs,telemetry.rs}`, `crates/crust-cli/src/{args.rs,lib.rs,live.rs}`, `crates/crust-mcp/src/{main.rs,protocol.rs}`, plus unit/integration tests.
- CI & scripts: `.github/workflows/release.yml`, `.github/workflows/deploy-web.yml`, `scripts/build-wasm`, `scripts/deploy-web`, `scripts/e2e-wasm-smoke.mjs`, `scripts/preflight.sh`, `scripts/test-deploy-web`, and release/workflow validation tests.
- Container stack: `.devcontainer/compose.yaml` (adds optional `profiles: [e2e]` Playwright sidecar only; `rust-devcontainer` remains single-image).
- No new Cargo dependencies, no `Cargo.lock` changes, no weakened coverage floor or lints, and no changes to `web/` zero-knowledge CSP or storage guarantees.

## Cross-Spec Impact

This change updates `release-observability`, `crust-cli`, `crust-mcp`, and `canvas-core` so every shipped surface derives its release version from `crust_core::version::release_version()`. It preserves `telemetry` privacy rules (Sentry events still carry only `release: crust@<version>`, `environment: desktop`, `operation`, and `session_id` with zero paths or PII), preserves `quality-gate` cache isolation (the single `prepare` job runs `just gate`), preserves `Strict HTTPS and Zero-Knowledge Web Privacy` (`version.json` is static local metadata with no external origins or server bindings, and the Playwright smoke test asserts zero outbound non-loopback requests), and keeps `crust-api` OpenAPI schema compatibility intact (`GET /v1/meta` retains its existing response fields).

## Surface Parity

- Desktop GUI: `crust` exposes `-V`/`--version`, displays the same version in `Help -> About Crust`, and emits Sentry release `crust@<version>` via `crust_core::version::release_version()`.
- WebAssembly: `scripts/build-wasm` stamps static `version.json` (`tag`, `version`, `sha`) from the same release tag/version contract; `scripts/e2e-wasm-smoke.mjs` verifies zero console/page errors, visible `#crust-canvas`, valid `/version.json`, and zero outbound non-loopback requests; `scripts/deploy-web` verifies live `https://crust.run/version.json` matches the deployed tag.
- CLI/OpenAPI/MCP: `crust-cli` exposes `-V`/`--version` and `version --json`, `crust-mcp` exposes `-V`/`--version` and MCP `initialize` `serverInfo.version`, and all three native binaries (`crust`, `crust-cli`, `crust-mcp`) are packaged and version-asserted together in `crust-linux-x86_64.tar.gz` backed by `crust_core::version::release_version()`.
