# Delta Specification: Release Observability

## ADDED Requirements

### Requirement: Continuous Deployment on Main
Pushing to `main` SHALL run `.github/workflows/release.yml` with the full gate suite, build `crust-linux-x86_64.tar.gz` and `SHA256SUMS`, resolve SemVer tag `v<workspace_version>-main.<run_number>.g<short_sha>` via `scripts/release-meta`, publish idempotently, and run `scripts/release-notify` mapped to compiled `crust@<version>`. Manual `v<version>` tags MUST keep producing verified draft releases ignoring `-main.` tags in changelogs.

#### Scenario: Green main push publishes a deterministic release
- GIVEN a push to `main` with `[workspace.package].version` equal to `0.1.0`, `GITHUB_RUN_NUMBER=42`, and short commit `0123456`
- WHEN `scripts/release-meta` computes the release metadata
- THEN it emits tag `v0.1.0-main.42.g0123456`, `mode=publish`, and `git-cliff` arguments targeting `--unreleased`, and `.github/workflows/release.yml` publishes idempotently after full gate verification and notifies Sentry `crust@0.1.0`

#### Scenario: Manual semver tag still produces a verified draft release
- GIVEN an explicit annotated tag push `v0.1.0` or `v0.2.0-rc.1` matching `[workspace.package].version` on an ancestor of `origin/main`
- WHEN `scripts/release-meta` computes the release metadata
- THEN it emits `tag=v<version>`, `mode=draft`, and `--latest --ignore-tags .*[-.]main\.` changelog args, and `.github/workflows/release.yml` creates a draft GitHub Release without publishing

#### Scenario: Release metadata helper enforces version and tag constraints
- GIVEN an unknown branch, a `-main.` or off-`main` tag push, a tag whose version mismatches `Cargo.toml`, or a non-numeric `GITHUB_RUN_NUMBER`
- WHEN `scripts/release-meta` runs
- THEN it exits non-zero with a clear diagnostic and emits no release outputs
