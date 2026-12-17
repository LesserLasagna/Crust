# Proposal: Continuous Deployment on Main

## Why

GitHub issue `#76` asks for Continuous Deployment: every green build on `main` should automatically publish a new GitHub Release instead of waiting for manual `vX.Y.Z` tag pushes. That also establishes the automated `main` release pipeline that upcoming multi-output WebAssembly (`#53`) and Cloudflare deployment (`#77`) work builds on.

## What Changes

- Update `.github/workflows/release.yml` (`name: Release`) to run on pushes to `main` (per-commit concurrency queue `release-${{ github.ref }}-${{ github.sha }}`) in addition to manual `v[0-9]*` tags, running the full gate suite (`kit-drift`, `just gate`, `test-posthog`, `test-dev-watch`, `test-release-health`), building `crust-linux-x86_64.tar.gz` + `SHA256SUMS`, generating `git-cliff` notes, publishing idempotently on `main`, and invoking `scripts/release-notify`.
- Add `scripts/release-meta` to validate `Cargo.toml` workspace SemVer version (including prereleases), ref type, `main` run metadata (`v<version>-main.<run_number>.g<short_sha>`), and manual tag ancestry/matching (`v<version>` draft with `--ignore-tags .*[-.]main\.`).
- Update `scripts/release-notify` so Sentry markers for CD builds associate with the compiled base `crust@<version>` while preserving the full CD tag on deploy names and webhooks.
- Extend `scripts/test-release-health` with real temporary Git fixtures covering `scripts/release-meta` and CD notifications in `scripts/release-notify`.
- Update `.github/workflows/release-notify.yml` pull-request trigger paths, `docs/observability.md`, and `docs/runbooks/operations.md`.

Affected crates/files: CI workflows, docs, and shell scripts only (`scripts/release-meta`, `scripts/release-notify`, `scripts/test-release-health`, `.github/workflows/release.yml`, `.github/workflows/release-notify.yml`, `docs/observability.md`, `docs/runbooks/operations.md`). No changes to `crust-core`, `crust-app`, `crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`, `Cargo.toml`, or `Cargo.lock`.

## Out of Scope

- WebAssembly build artifact (`crust-web-wasm.tar.gz`, tracked by `#53`).
- Cloudflare Pages/Workers deployment to `crust.lesserlasagna.com` (tracked by `#77`).
- Automatic workspace version bumping commits back into `main`.

## Cross-Spec Impact

- `release-observability`: adds `## Surface Parity` (`internal-only`) and `Requirement: Continuous Deployment on Main`; preserves `Requirement: Release Publication Notification` (`scripts/release-notify` accepts `v<version>-main.<run>.<sha>` via semver prerelease syntax `^v([0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.+-]+)?)$`).
- `telemetry`: unaffected; runtime `crust@<version>` reporting in `crates/crust-app/src/telemetry.rs` is unchanged.
- `paint-ui`, `canvas-core`, `png-io`, `crust-api`, `crust-cli`, `crust-mcp`, `alerting`, `error-insight`, `product-analytics`, `code-review`, `factory-pipeline`: unaffected.

## Surface Parity

- internal-only: configures GitHub Actions CI/CD release publishing and release-health automation; exposes no user-facing canvas, CLI, OpenAPI, or MCP behavior.
