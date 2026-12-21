## Context

See `proposal.md` for motivation and scope. Before this change:

- `.github/workflows/release.yml` runs a single linear job (`release`) that validates, builds only `crust` (dropping `crust-cli` and `crust-mcp`), builds WASM, publishes the GitHub Release, announces to Sentry/webhook, and duplicates Cloudflare CLI installation and deploy invocation from `.github/workflows/deploy-web.yml`.
- Version resolution is duplicated and inconsistent:
  - `crates/crust-app/src/updates.rs` and `crates/crust-cli/src/live.rs` each implement their own `running_version()` checking `CRUST_RELEASE_TAG` with fallback to `CARGO_PKG_VERSION`.
  - `crates/crust-app/src/telemetry.rs` hardcodes `concat!("crust@", env!("CARGO_PKG_VERSION"))`.
  - `crates/crust-mcp/src/main.rs` and `crates/crust-mcp/src/protocol.rs` hardcode `env!("CARGO_PKG_VERSION")`.
  - `crust` and `crust-cli` lack `-V`/`--version` CLI flags matching `crust-mcp`.
- `scripts/build-wasm` does not emit `version.json`, and `scripts/deploy-web` checks `/`, `/boot.js`, `/crust_app.js`, and `/crust_app_bg.wasm` but cannot prove the live site serves the newly deployed release tag.
- No automated headless browser smoke test verifies the packaged WebAssembly bundle at runtime.
- `scripts/preflight.sh` does not check that `wasm-bindgen` matches the pinned version in `Cargo.lock` (`0.2.130`).

## Goals / Non-Goals

**Goals**

- One authoritative version function (`crust_core::version::release_version()`) feeding every native binary, telemetry release tag, MCP handshake, CLI metadata, and matching the WASM `version.json` contract.
- True fan-out / fan-in DAG in `.github/workflows/release.yml` so native and WebAssembly outputs build and verify in parallel after a single `prepare` job, then merge under one `SHA256SUMS` before parallel `deploy-web` and `announce`.
- Eliminate deploy workflow duplication by making `.github/workflows/deploy-web.yml` callable via `workflow_call`.
- Prove WebAssembly runtime health before release publication via a zero-network headless Playwright smoke test (`scripts/e2e-wasm-smoke.mjs`) running in an optional `profiles: [e2e]` sidecar container.
- Prove live deployment version match via `https://crust.run/version.json`.
- Catch `wasm-bindgen` CLI / `Cargo.lock` drift early in `scripts/preflight.sh`.

**Non-Goals**

- Splitting `rust-devcontainer` into multiple base images.
- Adding new Cargo dependencies or changing `Cargo.lock`.
- Adding persistent server-side Cloudflare storage, API endpoints, or external network requests from the WebAssembly app.
- Changing release tag naming conventions (`v<workspace_version>-main.<run_number>.g<short_sha>` on `main`, `v<version>` draft on manual tags).

## Decisions

### 1. Single source of truth: `crust_core::version`

Add `crates/crust-core/src/version.rs` exported from `crates/crust-core/src/lib.rs`:

```rust
pub fn release_version() -> &'static str {
    let raw = option_env!("CRUST_RELEASE_TAG")
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .unwrap_or(env!("CARGO_PKG_VERSION"));
    raw.strip_prefix('v')
        .or_else(|| raw.strip_prefix('V'))
        .unwrap_or(raw)
}
```

Wait — note a subtle Rust compile-time constraint: `option_env!("CRUST_RELEASE_TAG")` and `env!("CARGO_PKG_VERSION")` are evaluated when compiling **`crust-core`**, which is a workspace crate sharing `[workspace.package].version` across `crust-core`, `crust-app`, `crust-cli`, and `crust-mcp`. Because `build-native` compiles the workspace with `CRUST_RELEASE_TAG=$RELEASE_TAG` in the environment, `crust-core` bakes the exact same release version string into all three binaries! To ensure Cargo rebuilds `crust-core` whenever `CRUST_RELEASE_TAG` changes, `crates/crust-core/build.rs` (or `cargo:rerun-if-env-changed=CRUST_RELEASE_TAG`) should declare sensitivity to `CRUST_RELEASE_TAG`. Alternatively, keeping a `const` helper `pub fn normalize_release_tag(raw: &str) -> &str` alongside `release_version()` allows thorough unit testing with arbitrary inputs without mutating process environment variables.

Callers wired to `crust_core::version::release_version()`:
- `crust` (`crates/crust-app`):
  - `-V` / `--version` CLI flag prints `crust <version>` and exits `0` without initializing GUI or telemetry.
  - `AppMetadata::current().version` (`Help -> About Crust` and `GET /v1/meta`).
  - `telemetry::Config::sentry_options` and `before_send` emit `crust@<version>` (instead of `concat!("crust@", env!("CARGO_PKG_VERSION"))`).
- `crust-cli` (`crates/crust-cli`):
  - `-V` / `--version` CLI flag prints `crust-cli <version>` and exits `0`.
  - `version --json` uses `crust_core::version::release_version()` for `"version"`.
- `crust-mcp` (`crates/crust-mcp`):
  - `-V` / `--version` CLI flag prints `crust-mcp <version>` and exits `0`.
  - MCP `initialize` response sets `serverInfo.version` to `crust_core::version::release_version()`.

### 2. Fan-out / fan-in DAG in `.github/workflows/release.yml`

```text
                  +--> build-native (crust, crust-cli, crust-mcp + --version assert) --+
prepare (gate,    |                                                                     |
  OpenSpec, meta, +--> build-wasm (build-wasm + version.json + Playwright E2E smoke) ---+--> publish-release (single SHA256SUMS)
  single SHA)                                                                           |        |
                                                                                        |        +--> deploy-web (workflow_call)
                                                                                        |        +--> announce (release-notify)
```

- **`prepare`**: runs once on the triggering `github.sha`, computes `tag`, `mode`, and `cliff_args` via `scripts/release-meta`, runs `scripts/in-container --no-fetch scripts/kit-drift`, `scripts/in-container just gate`, offline script tests (`test-posthog`, `test-dev-watch`, `test-release-health`, `test-deploy-web`, `test-build-wiki`), and OpenSpec validation (`scripts/check-spec-first cross-specs` and `scripts/openspec validate --all --strict --no-interactive`). Exports `tag`, `mode`, `cliff_args`, `sha`, and `version` (stripped of leading `v`) as job outputs.
- **`build-native`** (`needs: prepare`): builds `crust`, `crust-cli`, and `crust-mcp` together in `--release --locked --offline` with `CRUST_RELEASE_TAG=${{ needs.prepare.outputs.tag }}`. Runs `--version` on all three binaries and fails if any output does not contain the exact expected `version` (`${tag#v}`). Packages all three into `crust-linux-x86_64.tar.gz` and uploads it as a job artifact.
- **`build-wasm`** (`needs: prepare`): runs `scripts/build-wasm /reports/wasm-dist` with `CRUST_RELEASE_TAG=${{ needs.prepare.outputs.tag }}` and `CRUST_RELEASE_SHA=${{ needs.prepare.outputs.sha }}`. Stamps `version.json` with `{"tag":"<tag>","version":"<version>","sha":"<sha>"}`. Runs the headless Playwright E2E smoke test `scripts/e2e-wasm-smoke.mjs` against `/reports/wasm-dist` served on loopback. Packages `crust-web-wasm.tar.gz` and uploads it as a job artifact.
- **`publish-release`** (`needs: [prepare, build-native, build-wasm]`): downloads both tarballs, computes a single combined `SHA256SUMS` covering `crust-linux-x86_64.tar.gz` and `crust-web-wasm.tar.gz`, generates release notes with `git-cliff-action`, and creates/updates the GitHub Release idempotently (draft on manual `v<version>` tags, published on `main`). Exports `url`.
- **`deploy-web`** (`needs: [prepare, publish-release]`, `if: needs.prepare.outputs.mode == 'publish'`): invokes `./.github/workflows/deploy-web.yml` via `workflow_call` with `tag: ${{ needs.prepare.outputs.tag }}` and `allow_unconfigured: true` (passing required secrets cleanly).
- **`announce`** (`needs: [prepare, publish-release]`, `if: needs.prepare.outputs.mode == 'publish'`): runs `scripts/release-notify` with `RELEASE_TAG` and `RELEASE_URL`, mapping to Sentry `crust@<version>` and optional webhook.

All jobs retain SHA-pinned GitHub Actions, `persist-credentials: false`, least-privilege `permissions` (`contents: write` only on `publish-release`), and `actions/upload-artifact` for reports on failure/completion.

### 3. `version.json` stamping and smoke verification

`scripts/build-wasm` writes `$stage_dir/version.json` (and copies it to `$out_dir/version.json` alongside `_headers`, `index.html`, `boot.js`, `crust_app.js`, and `crust_app_bg.wasm`):

```json
{
  "tag": "v0.1.0-main.42.g0123456",
  "version": "0.1.0-main.42.g0123456",
  "sha": "0123456789abcdef0123456789abcdef01234567"
}
```

- Uses `jq -n` (no ad-hoc string concatenation) to guarantee valid JSON.
- `tag` comes from `CRUST_RELEASE_TAG` (fallback `v<CARGO_PKG_VERSION>` for local builds).
- `version` strips a single leading `v`/`V` from `tag`.
- `sha` comes from `CRUST_RELEASE_SHA` / `GITHUB_SHA` (fallback `git rev-parse HEAD`, or `"unknown"` when git metadata is unavailable).
- `scripts/deploy-web` validates:
  - Pre-deploy: `version.json` is non-empty valid JSON containing string fields `tag`, `version`, and `sha` (when verifying a release or when `--expect-tag` / `--release` is set, asserts `version.json.tag == expected_tag`).
  - Post-deploy: fetches `${SMOKE_URL}/version.json` (with the existing retry loop) and asserts HTTP `200`, valid JSON, and matching `tag` against the deployed release tag.
- `web/_headers` sets `Cache-Control: no-store` (or `no-cache`) on `/version.json` so smoke checks never see a stale cached version manifest after deployment.

### 4. Reusable `workflow_call` in `.github/workflows/deploy-web.yml`

Add `workflow_call` trigger accepting:
- `tag` (string, required)
- `allow_unconfigured` (boolean, default `false`)
- `smoke_url` (string, default `https://crust.run`)

and secrets:
- `CLOUDFLARE_API_TOKEN` (required: false)
- `CLOUDFLARE_ACCOUNT_ID` (required: false)

The existing `deploy` job handles `workflow_call`, `release` (`published`), and `workflow_dispatch`, avoiding duplicate Node/cf setup between workflows.

### 5. Headless Playwright E2E smoke test & optional sidecar

- Keep `rust-devcontainer` as a single unified image (no browser bloat added to the Rust toolchain container).
- Add an optional `e2e` service under `profiles: [e2e]` in `.devcontainer/compose.yaml` using a pinned Playwright image, hardened with `init: true`, `cap_drop: [ALL]`, `no-new-privileges:true`, resource limits, and mounting `/reports/wasm-dist` read-only (`${RDC_REPORTS:-../.reports}/wasm-dist:/reports/wasm-dist:ro`).
- Implement `scripts/e2e-wasm-smoke.mjs`:
  - Starts an in-process Node HTTP server bound strictly to `127.0.0.1` on an ephemeral port serving `/reports/wasm-dist` with accurate MIME types (`application/wasm` for `.wasm`, `text/javascript` for `.js`, `application/json` for `.json`, `text/html` for `.html`).
  - Intercepts every browser request and fails if any request targets a non-loopback origin (proving zero-knowledge offline execution).
  - Launches headless Chromium, navigates to `/`, captures `console` errors and `pageerror` events.
  - Asserts:
    - zero `console.error` messages and zero uncaught `pageerror` events,
    - `<canvas id="crust-canvas">` is attached, visible, and has non-zero bounding box,
    - `GET /version.json` returns HTTP `200`, valid JSON with non-empty `tag`, `version`, and `sha` (matching `EXPECT_TAG` if set),
    - zero outbound non-loopback requests.
  - Always shuts down browser and HTTP server cleanly in `finally`.

### 6. `wasm-bindgen` lockfile check in `scripts/preflight.sh`

Extend `scripts/preflight.sh` to:
- Extract the locked `wasm-bindgen` crate version from `Cargo.lock` (`name = "wasm-bindgen"`).
- Check `wasm-bindgen --version` (when `wasm-bindgen` is installed) and report a `MISSING` / mismatch failure when the CLI version differs from `Cargo.lock`, ensuring `scripts/build-wasm` never fails mid-release from schema mismatch.

## Risks / Trade-offs

- **Cargo env-var caching for `CRUST_RELEASE_TAG`**: Without `cargo:rerun-if-env-changed=CRUST_RELEASE_TAG` in `crates/crust-core/build.rs`, Cargo might reuse a cached `crust-core` rlib built with an older tag. Including the build script prevents stale versions.
- **Playwright image pull / sandbox variance**: Running Chromium with `cap_drop: [ALL]` and `no-new-privileges:true` may require `--disable-dev-shm-usage` or appropriate `shm_size` in the `e2e` sidecar. Keep it strictly optional (`profiles: [e2e]`) and verify against the pinned Playwright image.
- **Duplicate `release` event vs `workflow_call` deploy**: When `release.yml` publishes a release and calls `deploy-web.yml` via `workflow_call`, GitHub's `GITHUB_TOKEN` suppresses cascading `release: published` workflows — which is desirable here so production deploys run exactly once per release. Manual tags published later by a human still trigger `deploy-web.yml` via `release: published`.
- **`version.json` in `deploy-web` backwards compatibility**: When deploying a historical release archive built before `version.json` existed via `workflow_dispatch`, decide cleanly whether `--require-version-json` is passed from `release.yml` or validated unconditionally for new releases. `release.yml` passes strict tag matching; `scripts/test-deploy-web` tests both valid, mismatched, and missing cases.

## Migration Plan

1. Commit spec-first OpenSpec artifacts and synced living specs.
2. Add `crust_core::version` (with `build.rs` env-change tracking and unit tests) and wire `crust`, `crust-cli`, `crust-mcp`, and Sentry telemetry.
3. Update `scripts/build-wasm`, `web/_headers`, and `scripts/deploy-web` for `version.json` stamping and smoke verification; extend `scripts/test-deploy-web`.
4. Add `scripts/e2e-wasm-smoke.mjs`, optional `profiles: [e2e]` Playwright sidecar in `.devcontainer/compose.yaml`, and `wasm-bindgen` check in `scripts/preflight.sh`.
5. Refactor `.github/workflows/deploy-web.yml` (`workflow_call`) and `.github/workflows/release.yml` (fan-out/fan-in DAG); verify with `actionlint`, `shellcheck`, and offline tests.
6. Run `scripts/in-container just gate`, `scripts/check-spec-first cross-specs`, and `scripts/openspec validate --all --strict --no-interactive`.
7. Update documentation (`docs/observability.md`, `README.md`, `CONTRIBUTING.md`) and rebuild wiki checks.
