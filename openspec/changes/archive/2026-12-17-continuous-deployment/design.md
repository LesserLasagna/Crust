# Design: Continuous Deployment on Main

## Release Metadata (`scripts/release-meta`)

`scripts/release-meta` replaces the inline Python check in `.github/workflows/release.yml` with a unit-tested script checked by `shellcheck`:

- Reads `[workspace.package].version` from `${CARGO_TOML:-Cargo.toml}` using Python 3 stdlib `tomllib`.
- Modes:
  - `GITHUB_REF_TYPE=branch`: requires `GITHUB_REF_NAME == "main"`, numeric `GITHUB_RUN_NUMBER`, and 7+ hex character `RELEASE_SHA` (default `git rev-parse --short=7 HEAD`). Produces `tag=v<version>-main.<run_number>.<short_sha>`, `mode=publish`, and `cliff_args=--tag <tag> --unreleased --strip header --output .reports/RELEASE_NOTES.md`.
  - `GITHUB_REF_TYPE=tag`: rejects any `-main.` prerelease tag so automated `main` release tags cannot re-trigger a draft release, requires exact `v<version>` match against `Cargo.toml`, checks `git merge-base --is-ancestor HEAD origin/main` (unless `SKIP_ANCESTOR_CHECK=1` for offline unit tests), and produces `tag=v<version>`, `mode=draft`, and `cliff_args=--latest --strip header --output .reports/RELEASE_NOTES.md`.
- Supports `--github-output` to append `tag`, `mode`, and `cliff_args` lines to `$GITHUB_OUTPUT`, or prints `key=value` to stdout.

## Workflow (`.github/workflows/release.yml`)

- Triggers on `push` to `branches: [main]` and `tags: ["v[0-9]*"]`, guarding the `release` job with `if: github.ref == 'refs/heads/main' || (github.ref_type == 'tag' && !contains(github.ref_name, '-main.'))`.
- Keeps pinned action SHAs, `persist-credentials: false`, `permissions: { contents: write, packages: read }`, and offline container verification via `scripts/in-container just gate`.
- Builds `crust` in `--release`, packages `crust-linux-x86_64.tar.gz` + `SHA256SUMS`, ensures `.reports/RELEASE_NOTES.md` is non-empty (falling back to a concise single-line release summary when no conventional changelog entries exist since the last tag), creates either a draft (`mode == draft`) or published release (`mode == publish` with `--target "$GITHUB_SHA"`), and runs `scripts/release-notify` immediately for published releases (since releases created using `GITHUB_TOKEN` do not fire downstream `release: published` workflows).

## Surface Parity

- internal-only: GitHub Actions release pipeline and metadata validation script only; no desktop, CLI, OpenAPI, or MCP changes.
