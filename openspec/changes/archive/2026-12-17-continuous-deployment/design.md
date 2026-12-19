# Design: Continuous Deployment on Main

## Release Metadata (`scripts/release-meta`)

`scripts/release-meta` replaces the inline Python check in `.github/workflows/release.yml` with a unit-tested script checked by `shellcheck`:

- Reads `[workspace.package].version` from `Cargo.toml` in the checkout root using Python 3 stdlib `tomllib`.
- Modes:
  - `GITHUB_REF_TYPE=branch`: requires `GITHUB_REF_NAME == "main"`, numeric `GITHUB_RUN_NUMBER`, and 7+ hex character `GITHUB_SHA` (fallback `git rev-parse --short=7 HEAD`). Produces `tag=v<base_version>-main.<run_number>.g<short_sha>` (or `.main.` when `<base_version>` already contains a `-` prerelease, using `g<short_sha>` so leading-zero all-digit SHAs remain valid SemVer), `mode=publish`, and `cliff_args=--tag <tag> --unreleased --strip header --output .reports/RELEASE_NOTES.md`.
  - `GITHUB_REF_TYPE=tag`: rejects any `-main.` or `.main.` tag so automated `main` release tags cannot re-trigger a draft release, requires exact `v<version>` match against `Cargo.toml` (including SemVer prereleases like `0.2.0-rc.1`), checks `git merge-base --is-ancestor HEAD origin/main`, and produces `tag=v<version>`, `mode=draft`, and `cliff_args=--latest --ignore-tags .*[-.]main\. --strip header --output .reports/RELEASE_NOTES.md` so CD tags never truncate subsequent manual release notes.
- Emits `tag`, `mode`, and `cliff_args` on stdout for caller capture (`>>"$GITHUB_OUTPUT"`).

## Workflow (`.github/workflows/release.yml`) & Notification Identity

- Triggers on `push` to `branches: [main]` and `tags: ["v[0-9]*"]`, with concurrency `release-${{ github.ref }}-${{ github.sha }}` (`cancel-in-progress: false`) so rapid overlapping `main` pushes never cancel queued releases.
- Runs full verification (`scripts/kit-drift`, `just gate`, `just test-posthog`, `just test-dev-watch`, `scripts/test-release-health`), packages `crust-linux-x86_64.tar.gz` + `SHA256SUMS`, creates either a draft or idempotently published release (`gh release view` fallback + `--clobber` upload so reruns after failed notifications recover cleanly), and calls `scripts/release-notify`.
- `scripts/release-notify` maps any `-main.<run>.g<sha>` / `.main.<run>.g<sha>` suffix back to the base `crust@<version>` matching the compiled binary (`CARGO_PKG_VERSION`), while preserving the full tag for deploy `name` and webhook announcements.

## Surface Parity

- internal-only: GitHub Actions release pipeline and metadata validation script only; no desktop, CLI, OpenAPI, or MCP changes.
