# WI-021: Auto-Publish the GitHub Wiki

- **Status**: `done`
- **GitHub Issue**: `#87` (`feat(ci): auto-wiki — automatically publish docs and user guide to GitHub Wiki on main`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-17-auto-wiki/`](../../openspec/changes/archive/2026-12-17-auto-wiki/proposal.md); requirements synced into [`openspec/specs/wiki-publishing/spec.md`](../../openspec/specs/wiki-publishing/spec.md)
- **Area**: `.github/workflows/`, `scripts/`, `docs/runbooks/`
- **Target Branch**: `feat/issue-87-auto-wiki`
- **Scorers**: `code-quality`: `approve` (`1.0`), `spec-conformance`: `approve` (`1.0`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake auto-wiki
```

## Scope
Generate Crust's GitHub Wiki (`Home`, `_Sidebar`, User Guide: Tools & Shortcuts, Installation & Releases, FAQ & Troubleshooting, Contributing & Architecture) offline from `README.md`, `CONTRIBUTING.md`, `docs/`, and `openspec/specs/` with `scripts/wiki-generate`, and publish it on every relevant push to `main` through `.github/workflows/wiki.yml` and `scripts/wiki-publish`.

## Acceptance Criteria
- [x] `scripts/factory-intake auto-wiki` exits `0`.
- [x] `scripts/wiki-generate` builds the six pages deterministically, rewrites relative links to GitHub URLs, keeps fenced code verbatim, and fails without partial output on a missing source section.
- [x] `scripts/wiki-publish` mirrors pages into `Crust.wiki.git`, commits only on change, keeps `GITHUB_TOKEN` out of argv, URLs and clone config, and points at the bootstrap runbook when the clone fails.
- [x] `.github/workflows/wiki.yml` runs on `main` pushes touching docs, specs or wiki tooling and on `workflow_dispatch`, verifies pull requests without publishing, pins actions by SHA, and sets `persist-credentials: false`.
- [x] `docs/runbooks/operations.md` documents the one-time wiki bootstrap.
- [x] `scripts/test-wiki`, `scripts/openspec validate --all --strict --no-interactive`, and `scripts/in-container just gate` pass cleanly.

## Follow-up
- One-time manual bootstrap by a repository admin (enable Wikis and save the first page), per the `GitHub wiki` section of `docs/runbooks/operations.md`; the first automated publish fails with `cannot clone` until then.
