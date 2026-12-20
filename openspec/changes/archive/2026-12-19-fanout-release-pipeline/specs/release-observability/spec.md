# Delta Specification: release-observability

## MODIFIED Requirements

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
Publishing a release SHALL run `deploy-web` via reusable `workflow_call` in `.github/workflows/deploy-web.yml` to verify `SHA256SUMS`, deploy `crust-web-wasm.tar.gz` (with `web/_headers` and `version.json`) to `https://crust.run` (`crust.lesserlasagna.com`) via `cf deploy` and `web/cloudflare.config.ts`, and verify `/`, `/crust_app.js`, `application/wasm` `/crust_app_bg.wasm`, and live `/version.json` tag match. Unconfigured runs skip only with `--allow-unconfigured`.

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

## ADDED Requirements

### Requirement: Shared Release Version Contract
`crust_core::version::release_version()` SHALL be the single source of truth (`CRUST_RELEASE_TAG` stripped of leading `v`, fallback `CARGO_PKG_VERSION`), feeding `crust` (`-V`/`--version`, UI, Sentry `crust@<version>`), `crust-cli` (`-V`/`--version`, `version --json`), `crust-mcp` (`-V`/`--version`, `initialize` `serverInfo`), and WebAssembly `version.json` (`tag`, `version`, `sha`).

#### Scenario: All shipped outputs agree on one release tag version
- GIVEN a release build invoked with `CRUST_RELEASE_TAG=v0.1.0-main.42.g0123456` and commit SHA `0123456`
- WHEN `crust --version`, `crust-cli --version`, `crust-cli version --json`, `crust-mcp --version`, MCP `initialize`, Sentry telemetry options, and `version.json` are inspected
- THEN every native surface reports `0.1.0-main.42.g0123456`, Sentry reports `crust@0.1.0-main.42.g0123456`, and `version.json` records `tag: "v0.1.0-main.42.g0123456"`, `version: "0.1.0-main.42.g0123456"`, and the commit `sha`

### Requirement: Headless WebAssembly Smoke Test and E2E Sidecar
`build-wasm` SHALL run `scripts/e2e-wasm-smoke.mjs` via headless Playwright against the staged bundle on loopback to assert zero console/page errors, visible `#crust-canvas`, valid `/version.json`, and zero outbound non-loopback requests. `rust-devcontainer` SHALL remain single-image, with `.devcontainer/compose.yaml` adding an optional `profiles: [e2e]` Playwright sidecar mounting `/reports/wasm-dist` read-only.

#### Scenario: Playwright smoke test verifies client-side WASM startup and offline isolation
- GIVEN a built WebAssembly bundle in `/reports/wasm-dist` containing `index.html`, `boot.js`, `crust_app.js`, `crust_app_bg.wasm`, and `version.json`
- WHEN `scripts/e2e-wasm-smoke.mjs` executes in the `profiles: [e2e]` Playwright sidecar or CI `build-wasm` job
- THEN it serves the bundle strictly on `127.0.0.1`, verifies zero console/page errors, a visible non-zero `#crust-canvas`, valid `/version.json`, and zero outbound non-loopback requests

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
