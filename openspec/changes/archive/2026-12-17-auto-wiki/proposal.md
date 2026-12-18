# Proposal: Automated GitHub Wiki Publishing

## Why

GitHub issue `#87` (blocking `#88`'s Help -> Wiki menu link) requires Crust's GitHub Wiki (`https://github.com/LesserLasagna/Crust/wiki`) to stay continuously synchronized with `README.md`, `CONTRIBUTING.md`, `docs/`, and `openspec/specs/` on every push to `main`.

## What Changes

- Add `scripts/build-wiki` to deterministically compose `_Sidebar.md`, `Home.md`, `User-Guide.md`, `Installation-and-Releases.md`, `FAQ-and-Troubleshooting.md`, and `Contributing-and-Architecture.md` from committed repository documentation and `openspec/specs/` while preserving `.git/` and pruning obsolete `.md` files.
- Add offline tests in `scripts/test-build-wiki` (and `just test-build-wiki` / `just build-wiki` recipes in `justfile`), wired into `.github/workflows/gate.yml` and `.github/workflows/release.yml`.
- Add `.github/workflows/wiki.yml` using SHA-pinned checkouts (`persist-credentials: false`) to run `scripts/test-build-wiki` on PRs/pushes and publish wiki diffs to `Crust.wiki.git` on `main` pushes and `workflow_dispatch`.
- Document the one-time GitHub Wiki UI bootstrap requirement and local preview commands in `docs/runbooks/operations.md`.

## Cross-Spec Impact

- `release-observability`: adds `Requirement: Automated GitHub Wiki Publishing` and updates `## Surface Parity`.
- All other specs (`paint-ui`, `canvas-core`, `png-io`, `crust-api`, `crust-cli`, `crust-mcp`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- `internal-only:` CI/CD documentation publishing workflow and deterministic offline wiki generator; exposes no runtime GUI (`crust-app`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`) behavior.
