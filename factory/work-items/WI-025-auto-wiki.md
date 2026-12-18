# Work Item WI-025: Automated GitHub Wiki Publishing (#87)

- **Issue:** #87 (`feat(ci): auto-wiki — automatically publish docs and user guide to GitHub Wiki on main`)
- **Stage:** `done`
- **Owner:** LesserLasagna
- **Spec:** `openspec/changes/archive/2026-12-17-auto-wiki/` -> `openspec/specs/release-observability/spec.md`

## Acceptance Criteria

1. `scripts/build-wiki` deterministically produces `_Sidebar.md`, `Home.md`, `User-Guide.md`, `Installation-and-Releases.md`, `FAQ-and-Troubleshooting.md`, and `Contributing-and-Architecture.md` from repo docs and `openspec/specs/` while preserving `.git/` and pruning obsolete Markdown files.
2. `scripts/test-build-wiki` passes offline (verifying outputs, determinism across runs, stale `.md` pruning, `.git/` preservation, CLI flags) and is invoked by `just test-build-wiki`, `.github/workflows/wiki.yml`, `gate.yml`, and `release.yml`.
3. `.github/workflows/wiki.yml` uses SHA-pinned checkouts (`persist-credentials: false`), `contents: write` scoped to `publish`, safe token handling for `Crust.wiki.git`, and clear handling of the one-time GitHub Wiki UI bootstrap documented in `docs/runbooks/operations.md`.
