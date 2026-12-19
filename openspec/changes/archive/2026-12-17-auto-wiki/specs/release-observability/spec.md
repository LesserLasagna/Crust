# Delta Specification: Release Observability

## ADDED Requirements

### Requirement: Automated GitHub Wiki Publishing
`scripts/build-wiki` SHALL deterministically generate `_Sidebar.md`, `Home.md`, `User-Guide.md`, `Installation-and-Releases.md`, `FAQ-and-Troubleshooting.md`, and `Contributing-and-Architecture.md` from repo docs and `openspec/specs/`, cleaning stale `.md` files while keeping `.git/`, and `.github/workflows/wiki.yml` SHALL publish diffs on `main` pushes and `workflow_dispatch` (notice+exit 0 if uninitialized on push; fail on dispatch).

#### Scenario: Offline generator deterministically compiles repository docs and preserves git metadata
- GIVEN `README.md`, `CONTRIBUTING.md`, `docs/`, `openspec/specs/`, and an output directory containing `.git/HEAD` plus a stale `Obsolete.md`
- WHEN `scripts/build-wiki <OUT_DIR>` runs twice across two directories
- THEN identical deterministic content is generated across runs, `.git/HEAD` is preserved, `Obsolete.md` is removed, and all six wiki pages link cleanly via `_Sidebar.md`

#### Scenario: Wiki workflow publishes diffs safely and handles uninitialized wikis
- GIVEN `.github/workflows/wiki.yml` triggered on `main` push or `workflow_dispatch` with SHA-pinned checkouts and `persist-credentials: false`
- WHEN `Crust.wiki.git` already exists vs when the one-time GitHub Wiki UI bootstrap has not yet run
- THEN existing wikis receive a clean commit and push only when content changed, whereas an uninitialized wiki emits a notice and exits `0` on push while failing loudly on `workflow_dispatch`
