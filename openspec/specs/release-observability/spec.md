# release-observability Specification

## Purpose

Defines Crust's release observability: the release health dashboard kept as code (crash-free sessions, error count, and operation success rate per release), the operation transaction status it relies on, continuous deployment of `main` builds and the WebAssembly bundle to `https://crust.run` (and alias `crust.lesserlasagna.com`), automated GitHub Wiki publishing, and release notifications/Sentry markers.

## Surface Parity

- internal-only: configures GitHub Actions CI/CD release publishing (`.github/workflows/release.yml`, `.github/workflows/deploy-web.yml`, `.github/workflows/wiki.yml`), release metadata/deploy/wiki scripts (`scripts/release-meta`, `scripts/build-wasm`, `scripts/deploy-web`, `scripts/build-wiki`, `scripts/publish-wiki`, `scripts/release-notify`, `scripts/sentry-dashboard`), and Cloudflare static assets (`web/cloudflare.config.ts`, `web/_headers`, `web/index.html`, `web/boot.js`) preserving Desktop local document privacy alongside Web HTTPS + zero-knowledge client-side execution rather than adding commands to `crust-cli`, `openapi/crust-api.yaml`, or `crust-mcp`.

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
Pushing to `main` SHALL run `.github/workflows/release.yml` with the full gate suite, build two outputs (`crust-linux-x86_64.tar.gz` and `crust-web-wasm.tar.gz`) plus combined `SHA256SUMS`, resolve SemVer tag `v<workspace_version>-main.<run_number>.g<short_sha>` via `scripts/release-meta`, publish idempotently, and run `scripts/release-notify` mapped to `crust@<version>`. Manual `v<version>` tags keep creating draft releases ignoring `-main.` tags.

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

### Requirement: Continuous Deployment of WebAssembly Build to Cloudflare
Publishing a release SHALL verify `SHA256SUMS`, deploy `crust-web-wasm.tar.gz` (with `web/_headers`) to `https://crust.run` (and `crust.lesserlasagna.com`) via `cf deploy` and `web/cloudflare.config.ts`, and verify `/`, `/crust_app.js`, and `application/wasm` `/crust_app_bg.wasm`. Automatic runs without `CLOUDFLARE_API_TOKEN` SHALL skip cleanly with a notice when allowed; manual dispatch or partial config MUST fail loudly.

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
