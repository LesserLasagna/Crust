# Tasks: Automated GitHub Wiki Publishing (#87)

- [x] Author OpenSpec updates in `openspec/specs/release-observability/spec.md`, `openspec/changes/archive/2026-12-17-auto-wiki/`, and `factory/work-items/WI-025-auto-wiki.md`.
- [x] Implement `scripts/build-wiki`, offline tests in `scripts/test-build-wiki`, and `justfile` recipes (`build-wiki`, `test-build-wiki`).
- [x] Add `.github/workflows/wiki.yml`, wire `scripts/test-build-wiki` into `gate.yml` / `release.yml`, and document one-time Wiki bootstrap in `docs/runbooks/operations.md`.
- [x] Verify `scripts/test-build-wiki`, `shellcheck -x`, OpenSpec validation, full `just gate`, independent review, and merge/close Issue `#87`.
