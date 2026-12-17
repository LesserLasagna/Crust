# Delta Specification: Release Observability

## ADDED Requirements

### Requirement: Continuous Deployment on Main
Pushing to `main` SHALL run `.github/workflows/release.yml` to verify `scripts/in-container just gate`, build `crust-linux-x86_64.tar.gz` and `SHA256SUMS`, resolve deterministic tag `v<workspace_version>-main.<run_number>.<short_sha>` via `scripts/release-meta`, publish the GitHub Release, and run `scripts/release-notify`. Manual `v<version>` tags MUST keep producing verified draft releases while `-main.` tags are ignored.

#### Scenario: Green main push publishes a deterministic release
- GIVEN a push to `main` with `[workspace.package].version` equal to `0.1.0`, `GITHUB_RUN_NUMBER=42`, and short commit `abc1234`
- WHEN `scripts/release-meta` computes the release metadata
- THEN it emits tag `v0.1.0-main.42.abc1234`, `mode=publish`, and `git-cliff` arguments targeting `--unreleased`, and `.github/workflows/release.yml` publishes the release with `crust-linux-x86_64.tar.gz`, `SHA256SUMS`, and `scripts/release-notify` notifications after `just gate` passes

#### Scenario: Manual semver tag still produces a verified draft release
- GIVEN an explicit annotated tag push `v0.1.0` matching `[workspace.package].version` on an ancestor of `origin/main`
- WHEN `scripts/release-meta` computes the release metadata
- THEN it emits tag `v0.1.0`, `mode=draft`, and `--latest` changelog args, and `.github/workflows/release.yml` creates a draft GitHub Release without publishing

#### Scenario: Release metadata helper enforces version and tag constraints
- GIVEN an unknown branch, a `-main.` tag dispatched as a tag push, a tag whose version mismatches `Cargo.toml`, or a non-numeric `GITHUB_RUN_NUMBER`
- WHEN `scripts/release-meta` runs
- THEN it exits non-zero with a clear diagnostic and emits no release outputs
