## 1. Spec-first foundation

- [x] 1.1 Create OpenSpec change `openspec/changes/archive/2026-12-19-fanout-release-pipeline/` (`.openspec.yaml`, `proposal.md`, `design.md`, `tasks.md`, and delta specs).
- [x] 1.2 Sync living specs under `openspec/specs/` (`release-observability`, `crust-cli`, `crust-mcp`, `canvas-core`) while preserving all existing requirements and scenarios verbatim.
- [x] 1.3 Validate with `scripts/check-spec-first cross-specs` and `scripts/openspec validate --all --strict --no-interactive`.

## 2. Shared version contract (`crust_core::version`)

- [x] 2.1 Add `crates/crust-core/src/version.rs` (`release_version()` and tag normalization helper) and `crates/crust-core/build.rs` (`cargo:rerun-if-env-changed=CRUST_RELEASE_TAG`), export from `crates/crust-core/src/lib.rs`, and add unit tests.
- [x] 2.2 Wire `crust_core::version::release_version()` into `crust-cli` (`-V`/`--version` flag and `version --json`) with tests.
- [x] 2.3 Wire `crust_core::version::release_version()` into `crust-mcp` (`-V`/`--version` flag and MCP `initialize` `serverInfo.version`) with tests.
- [x] 2.4 Wire `crust_core::version::release_version()` into `crust-app` (`-V`/`--version` flag, `AppMetadata::current()`, and Sentry telemetry `crust@<version>`) with tests.

## 3. WebAssembly `version.json` stamping and deploy verification

- [x] 3.1 Update `scripts/build-wasm` to emit valid `version.json` (`tag`, `version`, `sha`) using `jq` and verify it is non-empty in the staged bundle.
- [x] 3.2 Update `web/_headers` to serve `/version.json` with cache-safe headers (`Cache-Control: no-cache` / `application/json`).
- [x] 3.3 Update `scripts/deploy-web` to validate bundle `version.json` and assert live `${SMOKE_URL}/version.json` matches the expected release tag; extend `scripts/test-deploy-web` for match, mismatch, and malformed cases.

## 4. Headless Playwright E2E smoke test and preflight check

- [x] 4.1 Add optional `profiles: [e2e]` Playwright sidecar service to `.devcontainer/compose.yaml` mounting `/reports/wasm-dist` read-only while keeping `rust-devcontainer` single-image.
- [x] 4.2 Implement `scripts/e2e-wasm-smoke.mjs` serving `/reports/wasm-dist` strictly on `127.0.0.1` and asserting zero console/page errors, visible `#crust-canvas`, valid `/version.json`, and zero outbound non-loopback requests.
- [x] 4.3 Extend `scripts/preflight.sh` to verify installed `wasm-bindgen` matches the locked version in `Cargo.lock`.

## 5. Fan-out / fan-in release DAG and `workflow_call` deduplication

- [x] 5.1 Refactor `.github/workflows/deploy-web.yml` to support `workflow_call` alongside `release: published` and `workflow_dispatch`, passing `tag`, `smoke_url`, and `allow_unconfigured`.
- [x] 5.2 Refactor `.github/workflows/release.yml` into `prepare` -> parallel `build-native` (`crust`, `crust-cli`, `crust-mcp` + `--version` assertions) & `build-wasm` (`build-wasm` + `version.json` + Playwright E2E smoke) -> `publish-release` (single `SHA256SUMS`) -> parallel `deploy-web` (`workflow_call`) & `announce` (`scripts/release-notify`).
- [x] 5.3 Verify all workflow files with `actionlint` and scripts with `shellcheck`.

## 6. Verification and documentation

- [x] 6.1 Run `scripts/in-container just gate`, `scripts/test-deploy-web`, `scripts/test-release-health`, `scripts/test-build-wiki`, and Playwright smoke verification against a built WASM bundle.
- [x] 6.2 Update relevant documentation (`docs/architecture.md`, `docs/observability.md`, `docs/runbooks/operations.md`, `scripts/build-wiki`) and verify `cargo xtask check` and `scripts/check-spec-first cross-specs`.
