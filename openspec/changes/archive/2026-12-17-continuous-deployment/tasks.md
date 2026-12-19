# Tasks: Continuous Deployment on Main

- [x] Update `openspec/specs/release-observability/spec.md` with `## Surface Parity` (`internal-only`) and `Requirement: Continuous Deployment on Main`
- [x] Add `scripts/release-meta` and extend offline tests in `scripts/test-release-health`
- [x] Update `.github/workflows/release.yml`, `.github/workflows/release-notify.yml`, and `docs/runbooks/operations.md`
- [x] Pass `scripts/test-release-health`, `scripts/check-spec-first`, `scripts/openspec validate --all --strict --no-interactive`, and `scripts/in-container just gate`
