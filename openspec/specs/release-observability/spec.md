# release-observability Specification

## Purpose

Defines Crust's release observability: the release health dashboard kept as code (crash-free sessions, error count, and operation success rate per release), the operation transaction status it relies on, the shared `crust_core::version::release_version()` contract across Desktop GUI, WebAssembly `version.json`, CLI, and MCP, the fan-out/fan-in 2-output release pipeline with headless Playwright E2E smoke verification, staged continuous deployment (`https://crust.lesserlasagna.com` staging with live Playwright E2E test-plan gate promoting to `https://crust.run`), automated GitHub Wiki publishing, and release notifications/Sentry markers.

## Cross-Spec Impact

- `canvas-core` owns the shared `crust_core::version::release_version()` and `format_window_title()` helpers used across Desktop, WebAssembly, CLI, OpenAPI, and MCP.
- `paint-ui` displays the versioned desktop window title and browser `document.title` verified against `/version.json` by `scripts/e2e-wasm-smoke.mjs`.
- `crust-cli`, `crust-api`, and `crust-mcp` preserve their existing canonical version contracts unchanged.

## Surface Parity

- Desktop GUI: `crust` consumes `crust_core::version::release_version()` for `-V`/`--version`, initial and live native window titles (`<document>[*] - Crust v<version>`), `Help -> About Crust`, and Sentry telemetry (`crust@<version>`), preserving local document privacy.
- WebAssembly: `scripts/build-wasm` stamps `version.json` (`tag`, `version`, `sha`) and the HTML-escaped `<title>Untitled - Crust v<version></title>` into `index.html` alongside `web/_headers`, `boot.js`, `crust_app.js`, and `crust_app_bg.wasm`; `web.rs` keeps `document.title` synchronized at startup and on live edits; `scripts/e2e-wasm-smoke.mjs` runs both on loopback against `/reports/wasm-dist` (in the optional `profiles: [e2e]` Playwright sidecar and `build-wasm`) and live against staging `https://crust.lesserlasagna.com` (`--url`) to verify edge TLS/security headers, zero console/page errors, visible `#crust-canvas`, `document.title` matching `/version.json`, interactive canvas/history/shortcut flows, zero cookies, and zero non-origin requests; `scripts/deploy-web` supports `--env staging|prod` (`crust-web-staging` -> `https://crust.lesserlasagna.com`, `crust-web` -> `https://crust.run`) and verifies live `/version.json` tag match.
- CLI/OpenAPI/MCP: `crust-cli` (`-V`/`--version`, `version --json`) and `crust-mcp` (`-V`/`--version`, MCP `initialize` `serverInfo.version`) consume the same `crust_core::version::release_version()`, are packaged and version-asserted alongside `crust` in `crust-linux-x86_64.tar.gz`, and preserve existing `GET /v1/meta` OpenAPI contract compatibility.

## Requirements

### Requirement: Release Health Dashboard
The repository SHALL keep a Sentry dashboard definition at `docs/dashboards/release-health.json` with widgets for crash-free sessions, error count, and operation success rate, each grouped by `release` for environment `desktop`, and `scripts/sentry-dashboard` MUST create or update it through the Sentry API.

#### Scenario: Dashboard groups every signal by release
- GIVEN the committed dashboard definition
- WHEN `scripts/test-release-health` inspects it
- THEN it finds `crash_free_rate(session)`, error `count()`, and `1 - failure_rate()` widgets whose columns include `release`

#### Scenario: Operator provisions the dashboard
- GIVEN `SENTRY_AUTH_TOKEN` and `SENTRY_ORG` are set
- WHEN the operator runs `scripts/sentry-dashboard`
- THEN it creates the dashboard (or updates `SENTRY_DASHBOARD_ID`) and prints its URL, and exits `1` when a setting is missing or the request fails

### Requirement: Operation Success Status
Each operation transaction SHALL carry status `ok` when the operation succeeded and `internal_error` when it failed, so the dashboard can compute the success rate, and it MUST NOT add any other attribute or content to the transaction.

#### Scenario: Status follows the operation result
- GIVEN consented telemetry with a Sentry DSN
- WHEN a successful and a failed operation are recorded
- THEN their transactions have status `ok` and `internal_error`

### Requirement: Release Publication Notification
Publishing a GitHub release SHALL run `scripts/release-notify`, which MUST create Sentry release `crust@<version>` with a `desktop` deploy marker when Sentry is configured and post the tag and URL to `RELEASE_WEBHOOK_URL` when set, emit a notice when neither is set, and fail on an invalid tag, partial Sentry settings, or a failed request.

#### Scenario: Release publication creates markers and a message
- GIVEN Sentry settings and a webhook are configured
- WHEN release `v1.2.3` is published
- THEN Sentry receives release `crust@1.2.3` and a `desktop` deploy, and the webhook receives a message naming `v1.2.3` and its URL

#### Scenario: Unconfigured notification skips cleanly
- GIVEN no Sentry settings and no webhook
- WHEN a release is published
- THEN the workflow emits a notice, sends no request, and succeeds

#### Scenario: Misconfiguration fails loudly
- GIVEN an invalid tag, only some Sentry settings, or a request that fails
- WHEN `scripts/release-notify` runs
- THEN it exits non-zero

### Requirement: Dashboard Documentation
`docs/observability.md` SHALL link the dashboard definition and explain how to provision it and configure release notifications.

#### Scenario: Operator finds the dashboard
- GIVEN an operator reading `docs/observability.md`
- WHEN they look for release health
- THEN the page links `docs/dashboards/release-health.json` and names the provisioning script and notification settings

### Requirement: Continuous Deployment on Main
Pushing to `main` SHALL run `.github/workflows/release.yml` as a fan-out/fan-in DAG: `prepare` (`release-meta`, `just gate`, OpenSpec checks), parallel `build-native` (`crust`, `crust-cli`, `crust-mcp` with `--version` checks) and `build-wasm` (`version.json`, Playwright smoke), `publish-release` (single `SHA256SUMS`), then `deploy-web` (`workflow_call`) and `announce` (`crust@<version>`). Manual `v<version>` tags create draft releases ignoring `-main.` tags.

#### Scenario: Green main push publishes two release artifacts
- GIVEN a push to `main` with `[workspace.package].version` equal to `0.1.0`, `GITHUB_RUN_NUMBER=42`, and short commit `0123456`
- WHEN `.github/workflows/release.yml` runs on `main`
- THEN it packages `crust-linux-x86_64.tar.gz`, `crust-web-wasm.tar.gz` (`index.html`, `crust_app.js`, `crust_app_bg.wasm`), and combined `SHA256SUMS`, publishes tag `v0.1.0-main.42.g0123456` idempotently, and notifies Sentry `crust@0.1.0`

#### Scenario: Manual semver tag still produces a verified draft release
- GIVEN an explicit annotated tag push `v0.1.0` or `v0.2.0-rc.1` matching `[workspace.package].version` on an ancestor of `origin/main`
- WHEN `scripts/release-meta` computes the release metadata
- THEN it emits `tag=v<version>`, `mode=draft`, and `--latest --ignore-tags .*[-.]main\.` changelog args, and `.github/workflows/release.yml` creates a draft GitHub Release without publishing

#### Scenario: Release metadata helper enforces version and tag constraints
- GIVEN an unknown branch, a `-main.` or off-`main` tag push, a tag whose version mismatches `Cargo.toml`, or a non-numeric `GITHUB_RUN_NUMBER`
- WHEN `scripts/release-meta` runs
- THEN it exits non-zero with a clear diagnostic and emits no release outputs

#### Scenario: Fan-out DAG builds native binaries and WASM in parallel after prepare
- GIVEN a green `prepare` job outputting one commit SHA, `tag`, `version`, `mode`, and `cliff_args` after `just gate` and OpenSpec validation
- WHEN `build-native` and `build-wasm` run concurrently
- THEN `build-native` compiles `crust`, `crust-cli`, and `crust-mcp` together with `CRUST_RELEASE_TAG`, asserts all three `--version` outputs match `version`, packages `crust-linux-x86_64.tar.gz`, and `publish-release` merges both artifacts under one `SHA256SUMS` before parallel `deploy-web` (`workflow_call`) and `announce`

#### Scenario: Shared release version and preflight keep all outputs aligned
- GIVEN `crust_core::version::release_version()` (`CRUST_RELEASE_TAG` stripped of leading `v`, fallback `CARGO_PKG_VERSION`) and `scripts/preflight.sh` checking that `wasm-bindgen` matches `Cargo.lock`
- WHEN a release build produces `crust`, `crust-cli`, `crust-mcp`, Sentry telemetry, and WebAssembly `version.json` (`tag`, `version`, `sha`)
- THEN `crust` (`-V`/`--version`, UI, Sentry `crust@<version>`), `crust-cli` (`-V`/`--version`, `version --json`), `crust-mcp` (`-V`/`--version`, MCP `initialize` `serverInfo`), and `version.json` all derive from the same release tag/version contract, while `rust-devcontainer` remains single-image with optional `profiles: [e2e]` Playwright sidecar in `.devcontainer/compose.yaml` mounting `/reports/wasm-dist` read-only

### Requirement: Continuous Deployment of WebAssembly Build to Cloudflare
Publishing a release SHALL run `.github/workflows/deploy-web.yml` in three stages: `deploy-staging` (`crust-web-staging`, `https://crust.lesserlasagna.com`), `e2e-staging` (live Playwright test plan), and `deploy-prod` (`crust-web`, `https://crust.run`), pinning exact commit SHA and archive SHA-256 digest from staging to production, blocking production on staging failure, and exposing `workflow_dispatch` `target` (`promote|staging|prod`).

#### Scenario: Staging deploys before live E2E test plan gates production promotion
- GIVEN a published release containing `crust-web-wasm.tar.gz` and `SHA256SUMS` plus valid Cloudflare credentials
- WHEN `.github/workflows/deploy-web.yml` runs promotion (`workflow_call` or `workflow_dispatch` `target=promote`)
- THEN `deploy-staging` resolves the authoritative full commit SHA, deploys to `crust-web-staging` via `cf deploy --mode staging`, verifies strict headers, MIME, and `/version.json`, exports `smoke_url`, `sha`, `archive_sha256`, and `asset_digests`, `e2e-staging` runs `scripts/e2e-wasm-smoke.mjs --url <smoke_url>` with exact `EXPECTED_RELEASE_TAG`, `EXPECTED_RELEASE_SHA`, and `EXPECTED_ASSET_DIGESTS`, and `deploy-prod` promotes the exact digest-pinned archive to `crust-web` (`https://crust.run`) only after `e2e-staging` succeeds

#### Scenario: Manual dispatch supports staging-only deploys and production rollback
- GIVEN an operator dispatching `.github/workflows/deploy-web.yml`
- WHEN `target=staging` or `target=prod` is selected
- THEN `target=staging` deploys and tests only `https://crust.lesserlasagna.com` without modifying `crust.run`, `target=prod` requires an explicit non-blank release `tag` (verifying its exact commit SHA unless `allow_legacy_manifest=true`) for emergency rollback or cutover, `allow_legacy_manifest=true` is rejected outside `target=prod`, and unknown or wrongly cased `target` values fail closed

#### Scenario: Published release verifies checksums, deploys via cf, and passes smoke checks
- GIVEN a published release containing `crust-web-wasm.tar.gz` and `SHA256SUMS` plus valid Cloudflare credentials
- WHEN `scripts/deploy-web --release <tag>` runs
- THEN it verifies `SHA256SUMS` before extraction, ensures `_headers` is present, invokes `cf deploy` against `web/cloudflare.config.ts`, and verifies HTTP `200` with `<canvas id="crust-canvas">`, `/crust_app.js`, and `application/wasm` on `/crust_app_bg.wasm`

#### Scenario: Unconfigured Cloudflare credentials skip cleanly only when allowed
- GIVEN no `CLOUDFLARE_API_TOKEN` is set
- WHEN `scripts/deploy-web` runs with `--allow-unconfigured` vs without it
- THEN with `--allow-unconfigured` it emits a notice and exits `0` without calling `cf`, while without `--allow-unconfigured` (or when account/target settings are partial) it exits non-zero

#### Scenario: WebAssembly build bundles Cloudflare cache and MIME headers
- GIVEN `web/_headers` defining `index.html`, `.js`, and `application/wasm` `.wasm` headers
- WHEN `scripts/build-wasm` packages the bundle
- THEN `_headers` is included and verified alongside `index.html`, `crust_app.js`, and `crust_app_bg.wasm`

#### Scenario: Reusable deploy workflow verifies live version.json tag match
- GIVEN `release.yml` invokes `.github/workflows/deploy-web.yml` via `workflow_call` with `tag` after `publish-release`
- WHEN `scripts/deploy-web` checks the extracted bundle and live `https://crust.run/version.json`
- THEN it validates `version.json` contains `tag`, `version`, and `sha`, fails on missing/malformed metadata or tag mismatch, and confirms live `/version.json` reports the deployed `tag`

#### Scenario: Build-time Playwright smoke checks WASM startup and offline isolation
- GIVEN `scripts/build-wasm` produced `/reports/wasm-dist` with `version.json`
- WHEN `build-wasm` (or the optional `profiles: [e2e]` sidecar) runs `scripts/e2e-wasm-smoke.mjs`
- THEN it verifies zero console/page errors, visible `#crust-canvas`, valid `/version.json`, and zero outbound non-loopback requests

### Requirement: Strict HTTPS and Zero-Knowledge Web Privacy
`crust.run` and `crust.lesserlasagna.com` SHALL enforce HTTPS-only serving (`http://` -> `https://` `301`/`308`, HSTS, `upgrade-insecure-requests`), hardened `web/_headers` (`Content-Security-Policy` with `connect-src 'self'` and external `web/boot.js`, `Referrer-Policy: no-referrer`, `X-Content-Type-Options: nosniff`, `Permissions-Policy`), and strict zero-knowledge client-side isolation (no server storage bindings, third-party URLs, cookies, or `wasm32` telemetry).

#### Scenario: Deploy smoke verification enforces HTTPS redirect and security headers
- GIVEN a deployed bundle at `https://crust.run` or an insecure `http://` `--smoke-url`
- WHEN `scripts/deploy-web` validates the target URL and runs post-deploy smoke checks
- THEN non-HTTPS `--smoke-url` values are rejected before deployment, HTTP requests verify a permanent `301`/`308` `Location: https://` redirect, and HTTPS `/` responses verify `Strict-Transport-Security`, hardened `Content-Security-Policy`, `Referrer-Policy: no-referrer`, `X-Content-Type-Options: nosniff`, and `Permissions-Policy` alongside `/boot.js`, `/crust_app.js`, and `application/wasm`

#### Scenario: Zero-knowledge bundle contains no server persistence or third-party origins
- GIVEN `web/cloudflare.config.ts`, `web/index.html`, `web/boot.js`, and `crates/crust-app/Cargo.toml`
- WHEN pre-deploy bundle verification and `scripts/test-deploy-web` inspect them
- THEN `cloudflare.config.ts` declares zero server persistence bindings (`entrypoint`, `kv_namespaces`, `r2_buckets`, `d1_databases`), `index.html` and `boot.js` contain no external URLs or inline script bodies, and `sentry`/`ureq` network clients stay gated off `wasm32`

### Requirement: Automated GitHub Wiki Publishing
`scripts/build-wiki` SHALL deterministically generate `_Sidebar.md`, `Home.md`, `User-Guide.md`, `Installation-and-Releases.md`, `FAQ-and-Troubleshooting.md`, and `Contributing-and-Architecture.md` from repo docs and `openspec/specs/`, cleaning stale `.md` files while keeping `.git/`, and `.github/workflows/wiki.yml` SHALL publish diffs on `main` pushes and `workflow_dispatch` (notice+exit 0 if uninitialized on push; fail on dispatch).

#### Scenario: Offline generator deterministically compiles repository docs and preserves git metadata
- GIVEN `README.md`, `CONTRIBUTING.md`, `docs/`, `openspec/specs/`, and an output directory containing `.git/HEAD` plus a stale `Obsolete.md`
- WHEN `scripts/build-wiki <OUT_DIR>` runs twice across two directories
- THEN identical deterministic content is generated across runs, `.git/HEAD` is preserved, `Obsolete.md` is removed, and all six wiki pages link cleanly via `_Sidebar.md`

#### Scenario: Wiki workflow publishes diffs safely and handles uninitialized wikis
- GIVEN `.github/workflows/wiki.yml` triggered on `main` push or `workflow_dispatch` with SHA-pinned checkouts and `persist-credentials: false`
- WHEN `Crust.wiki.git` already exists vs when the one-time GitHub Wiki UI bootstrap has not yet run
- THEN existing wikis receive a clean commit and push only when content changed, whereas an uninitialized wiki emits a notice and exits `0` on push while failing loudly on `workflow_dispatch`

### Requirement: Shared Release Version Contract
`crust_core::version::release_version()` SHALL be the single source of truth (`CRUST_RELEASE_TAG` stripped of leading `v`, fallback `CARGO_PKG_VERSION`), feeding `crust` (`-V`/`--version`, window title, UI, Sentry `crust@<version>`), `crust-cli` (`-V`/`--version`, `version --json`), `crust-mcp` (`-V`/`--version`, `initialize` `serverInfo`), and WebAssembly `index.html` `<title>`, `document.title`, and `version.json` (`tag`, `version`, `sha`).

#### Scenario: All shipped outputs agree on one release tag version
- GIVEN a release build invoked with `CRUST_RELEASE_TAG=v0.1.0-main.42.g0123456` and commit SHA `0123456`
- WHEN `crust --version`, desktop window title, `crust-cli --version`, `crust-cli version --json`, `crust-mcp --version`, MCP `initialize`, Sentry telemetry options, WebAssembly `index.html` `<title>` / `document.title`, and `version.json` are inspected
- THEN every native surface reports `0.1.0-main.42.g0123456`, desktop and WebAssembly titles display `Untitled - Crust v0.1.0-main.42.g0123456`, Sentry reports `crust@0.1.0-main.42.g0123456`, and `version.json` records `tag: "v0.1.0-main.42.g0123456"`, `version: "0.1.0-main.42.g0123456"`, and the commit `sha`

### Requirement: Headless WebAssembly Smoke Test and E2E Sidecar
`build-wasm` SHALL run `scripts/e2e-wasm-smoke.mjs` via headless Playwright against the staged bundle on loopback to assert zero console/page errors, visible `#crust-canvas`, `document.title` matching `Untitled - Crust v<version>`, valid `/version.json`, and zero outbound non-loopback requests. `rust-devcontainer` SHALL remain single-image, with `.devcontainer/compose.yaml` adding an optional `profiles: [e2e]` Playwright sidecar mounting `/reports/wasm-dist` read-only.

#### Scenario: Playwright smoke test verifies client-side WASM startup and offline isolation
- GIVEN a built WebAssembly bundle in `/reports/wasm-dist` containing `index.html`, `boot.js`, `crust_app.js`, `crust_app_bg.wasm`, and `version.json`
- WHEN `scripts/e2e-wasm-smoke.mjs` executes in the `profiles: [e2e]` Playwright sidecar or CI `build-wasm` job
- THEN it serves the bundle strictly on `127.0.0.1`, verifies zero console/page errors, a visible non-zero `#crust-canvas`, `document.title` equal to `Untitled - Crust v<version>` matching `/version.json`, valid `/version.json`, and zero outbound non-loopback requests

#### Scenario: Live Playwright E2E test plan validates edge headers, interactive canvas flows, and zero-knowledge isolation
- GIVEN a live HTTPS staging deployment at `https://crust.lesserlasagna.com`
- WHEN `scripts/e2e-wasm-smoke.mjs --url https://crust.lesserlasagna.com` runs with `EXPECTED_RELEASE_TAG`
- THEN it verifies HTTP-to-HTTPS `301`/`308` redirect, hardened edge security headers, `application/wasm`, `#crust-canvas` mount, `/version.json` match, interactive stroke/undo/redo/shortcut title transitions, zero cookies, zero console/page errors, and zero outbound non-origin requests

#### Scenario: Default devcontainer stack stays single-image without starting E2E
- GIVEN `.devcontainer/compose.yaml`
- WHEN standard `dev` or `tools` services are started without `--profile e2e`
- THEN `rust-devcontainer` remains unchanged as a single image and the Playwright sidecar does not start unless explicitly selected

### Requirement: Wasm-Bindgen Lockfile Preflight Check
`scripts/preflight.sh` SHALL verify that the installed `wasm-bindgen` CLI version matches the pinned `wasm-bindgen` crate version in `Cargo.lock`, reporting any mismatch as a preflight failure without installing or modifying tools.

#### Scenario: Preflight detects wasm-bindgen version mismatch against Cargo.lock
- GIVEN `Cargo.lock` pins `wasm-bindgen` to version `X` and `wasm-bindgen --version` reports version `Y != X`
- WHEN `scripts/preflight.sh` runs
- THEN it reports the version mismatch and exits non-zero without installing or updating any tool

### Requirement: Continuous-Delivery Release Retention and Pruning
`scripts/prune-cd-releases` SHALL prune published CD releases/tags matching `^v<semver>[-.]main\.<n>\.g<sha7>$` beyond the newest `CD_RELEASE_KEEP` (default `10`, ordered by run number then timestamp), preserving SemVer releases, drafts, `latest`, and the live `crust.run/version.json` tag, and failing closed on non-404 API errors. `release.yml` SHALL invoke it after `publish-release` and `deploy-web`.

#### Scenario: Automated CD pruning keeps newest N releases and preserves protected releases
- GIVEN a repository containing manual SemVer releases (`v0.1.0`, `v0.2.0-rc.1`), draft releases, a `latest` release, a live `crust.run` release tag, and more than `CD_RELEASE_KEEP` published CD releases
- WHEN `scripts/prune-cd-releases --keep N` runs
- THEN only published CD releases older than the newest `N` (by numeric run number) that are neither `latest` nor the live `crust.run` tag are deleted via `gh release delete <tag> --cleanup-tag --yes`, and all manual SemVer, draft, `latest`, and live releases remain untouched

#### Scenario: Dry-run and fail-closed guards prevent accidental release deletion
- GIVEN `--dry-run`, an invalid `--keep` value (`0` or non-numeric), an unreachable or HTTP 500 live `version.json` endpoint without `--skip-live-check`, or a non-404 error querying `releases/latest`
- WHEN `scripts/prune-cd-releases` runs
- THEN `--dry-run` performs zero deletions and logs what would be removed, HTTP 404 on `/version.json` emits a notice and proceeds safely (for pre-manifest deploys), and invalid counts or non-404 errors exit non-zero without deleting any release
