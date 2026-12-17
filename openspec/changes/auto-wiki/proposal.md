# Proposal: Auto-Publish the GitHub Wiki from Repository Docs

## Why

GitHub issue `#87` asks for Crust's GitHub Wiki (`https://github.com/LesserLasagna/Crust/wiki`) to be generated and published automatically on every push to `main`, so users and contributors always read an up-to-date wiki without anyone editing pages by hand. Today the wiki is empty and the documentation lives only in `README.md`, `CONTRIBUTING.md`, `docs/`, and `openspec/specs/`.

## What Changes

- Add `scripts/wiki-generate`: an offline, deterministic generator (Bash with an embedded Python 3 standard-library program) that builds `Home.md`, `_Sidebar.md`, `User-Guide.md` (User Guide: Tools & Shortcuts), `Installation-and-Releases.md`, `FAQ-and-Troubleshooting.md`, and `Contributing-and-Architecture.md` from named sections of `README.md`, `CONTRIBUTING.md`, `docs/`, and `openspec/specs/`.
- Add `scripts/wiki-publish`: clones `<owner>/<name>.wiki.git`, mirrors the generated pages into it, and commits and pushes only when the content changed. `GITHUB_TOKEN` is passed as an HTTP authorization header through `GIT_CONFIG_*` environment variables, never in the remote URL, argv, or the clone's `.git/config`.
- Add `scripts/test-wiki` (offline tests against fixture trees, the real repository, and local bare Git repositories) and the `just test-wiki` recipe.
- Add `.github/workflows/wiki.yml`: runs on pushes to `main` that touch the wiki sources or the wiki tooling and on `workflow_dispatch` (verify, then publish with `contents: write`), and on pull requests touching the same paths (verify only, no publish). Actions are pinned by commit SHA and every checkout sets `persist-credentials: false`.
- Document the wiki pipeline and its one-time bootstrap (GitHub creates `Crust.wiki.git` only after the first page is saved in the web UI) in `docs/runbooks/operations.md`, and link the wiki from `README.md`.

Affected files: `.github/workflows/wiki.yml`, `scripts/wiki-generate`, `scripts/wiki-publish`, `scripts/test-wiki`, `justfile`, `README.md`, `docs/runbooks/operations.md`, and the new `openspec/specs/wiki-publishing/spec.md` capability. No changes to `crust-core`, `crust-app`, `crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`, `Cargo.toml`, `Cargo.lock`, or `deny.toml` (no new dependencies or licenses).

## Out of Scope

- Hand-written wiki content: the wiki is a generated mirror, and manual page edits are overwritten by the next publish.
- Publishing rustdoc API documentation (already handled by `.github/workflows/docs.yml` on GitHub Pages).
- Rendering every file in `docs/` verbatim; only the named sections listed in `design.md` are copied.
- Any change to the paint feature set, the desktop GUI, or the CLI, OpenAPI, and MCP surfaces.

## Cross-Spec Impact

- `wiki-publishing` (new): owns the generator, the publisher, the workflow, and the bootstrap runbook requirements. Its requirement titles are unique across all capabilities.
- `release-observability`: unaffected. `Continuous Deployment on Main` keeps running `.github/workflows/release.yml` on `main`; the wiki workflow is a separate workflow with its own concurrency group (`wiki`) and only reads the `Releases and rollback` runbook section as wiki source text.
- `code-review`: compatible. `Reviewer Trust Boundary` stays satisfied: `.github/workflows/wiki.yml` never triggers on `pull_request_target`, and every checkout sets `persist-credentials: false`, which the `cargo xtask check` workflow checks enforce for `pull_request` workflows.
- `quality-gate`: unaffected. `just gate` is unchanged apart from `shellcheck` and `actionlint` covering the new scripts and workflow, which it already discovers automatically.
- `factory-pipeline`: compatible. The change is spec-first and declares `internal-only` surface parity, as `Dual-Surface Feature Parity Enforcement` requires.
- `paint-ui`, `canvas-core`, `png-io`: unaffected; their living specs are only read as wiki source text, never modified.
- `crust-api`, `crust-cli`, `crust-mcp`, `telemetry`, `alerting`, `error-insight`, `product-analytics`: unaffected.

## Surface Parity

- internal-only: a GitHub Actions documentation publishing pipeline and offline generator and publisher scripts; it exposes no runtime behavior in the Desktop GUI (`crust-app`) or in the CLI / OpenAPI / MCP surfaces (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`).
