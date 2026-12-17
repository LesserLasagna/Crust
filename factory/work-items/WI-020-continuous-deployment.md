# WI-020: Continuous Deployment on Main

- **Status**: `done`
- **GitHub Issue**: `#76` (`feat(ci): continuous deployment — publish a new GitHub Release on every main build`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-17-continuous-deployment/`](../../openspec/changes/archive/2026-12-17-continuous-deployment/proposal.md); requirements synced into [`openspec/specs/release-observability/spec.md`](../../openspec/specs/release-observability/spec.md)
- **Area**: `.github/workflows/`, `scripts/`, `docs/runbooks/`
- **Target Branch**: `feat/issue-76-continuous-deployment`

## Scope
Publish a non-draft GitHub Release (`crust-linux-x86_64.tar.gz`, `SHA256SUMS`, `git-cliff` release notes, and `scripts/release-notify` notifications) automatically on every green push to `main` via `.github/workflows/release.yml` and `scripts/release-meta`, while preserving verified manual `v<version>` draft releases.

## Acceptance Criteria
- [x] Pushing to `main` runs `scripts/in-container just gate`, packages `crust-linux-x86_64.tar.gz` + `SHA256SUMS`, and publishes a GitHub Release tagged `v<version>-main.<run_number>.<short_sha>`.
- [x] Explicit manual `v<version>` tag pushes continue creating verified draft releases and ignore `-main.` tags.
- [x] `scripts/release-meta` is covered by offline tests in `scripts/test-release-health`.
- [x] `scripts/openspec validate --all --strict --no-interactive`, `scripts/check-spec-first`, and `scripts/in-container just gate` pass cleanly.
