# Delta Specification: Release Observability

## MODIFIED Requirements

### Requirement: Continuous Deployment on Main
Pushing to `main` SHALL run `.github/workflows/release.yml` with the full gate suite, build two outputs (`crust-linux-x86_64.tar.gz` and `crust-web-wasm.tar.gz`) plus combined `SHA256SUMS`, resolve SemVer tag `v<workspace_version>-main.<run_number>.g<short_sha>` via `scripts/release-meta`, publish idempotently, and run `scripts/release-notify` mapped to `crust@<version>`. Manual `v<version>` tags keep creating draft releases ignoring `-main.` tags.

#### Scenario: Green main push publishes two release artifacts
- GIVEN a push to `main` with `[workspace.package].version` equal to `0.1.0`, `GITHUB_RUN_NUMBER=42`, and short commit `0123456`
- WHEN `.github/workflows/release.yml` runs on `main`
- THEN it packages `crust-linux-x86_64.tar.gz`, `crust-web-wasm.tar.gz` (`index.html`, `crust_app.js`, `crust_app_bg.wasm`), and combined `SHA256SUMS`, publishes tag `v0.1.0-main.42.g0123456` idempotently, and notifies Sentry `crust@0.1.0`
