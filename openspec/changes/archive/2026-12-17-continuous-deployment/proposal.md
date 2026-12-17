# Proposal: Continuous Deployment on Main

## Why

GitHub issue `#76` asks for Continuous Deployment: every green build on `main` should automatically publish a new GitHub Release instead of waiting for manual `vX.Y.Z` tag pushes. That also establishes the automated `main` release pipeline that upcoming multi-output WebAssembly (`#53`) and Cloudflare deployment (`#77`) work builds on.

## What Changes

- Update `.github/workflows/release.yml` (`name: Release`) to run on pushes to `main` in addition to manual `v[0-9]*` tags, gating every release with `scripts/in-container just gate`, building `crust-linux-x86_64.tar.gz` + `SHA256SUMS`, generating `git-cliff` notes, publishing a non-draft GitHub Release on `main` pushes, and invoking `scripts/release-notify`.
- Add `scripts/release-meta` to validate `Cargo.toml` workspace version, ref type, `main` run metadata (`v<version>-main.<run_number>.<short_sha>`), and manual semver tag ancestry/matching (`v<version>` draft), keeping `-main.` tags from re-triggering the draft flow.
- Extend `scripts/test-release-health` with offline tests covering `scripts/release-meta` and tag compatibility with `scripts/release-notify`.
- Update `.github/workflows/release-notify.yml` pull-request trigger paths and `docs/runbooks/operations.md` release documentation.

Affected crates/files: CI workflows and shell scripts only (`scripts/release-meta`, `scripts/test-release-health`, `.github/workflows/release.yml`, `.github/workflows/release-notify.yml`, `docs/runbooks/operations.md`). No changes to `crust-core`, `crust-app`, `crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`, `Cargo.toml`, or `Cargo.lock`.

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
