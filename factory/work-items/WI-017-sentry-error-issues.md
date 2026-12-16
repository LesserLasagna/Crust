# WI-017: Sentry Errors Become GitHub Issues

- **Status**: `done`
- **GitHub Issue**: `#19` (`feat(telemetry): turn new Sentry errors into GitHub issues`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-16-sentry-error-issues/`](../../openspec/changes/archive/2026-12-16-sentry-error-issues/proposal.md); requirements synced into [`openspec/specs/error-insight/spec.md`](../../openspec/specs/error-insight/spec.md)
- **Area**: `scripts/`, `.github/workflows/`, `docs/`, `PRIVACY.md`, `justfile`
- **Target Branch**: `feat/issue-19-sentry-error-issues`
- **Scorers**: `code-quality`: `approve` (`0.9`), `spec-conformance`: `approve` (`0.9`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake sentry-error-issues
```

## Scope
An automation turns each new Sentry error group into a GitHub issue labelled
`type: bug` and `needs-triage`, linking back to the Sentry group and event
without copying user paths or document data, and updates that issue for
duplicate events instead of opening new ones.

## Acceptance Criteria
- [x] `scripts/factory-intake sentry-error-issues` exits `0`.
- [x] `scripts/sentry-issues` opens one issue per new error group with labels `type: bug` and `needs-triage` (offline test).
- [x] Issues link to the Sentry group and latest event and contain no user paths or document data (offline test with a private path in every free-text field).
- [x] Duplicate events update the existing issue; unchanged groups make no call; a closed issue reopens only for newer events (offline tests).
- [x] `.github/workflows/sentry-issues.yml` runs the sync hourly when configured and the offline tests on relevant pushes and pull requests.
- [x] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [x] OpenSpec change archived into the `error-insight` living spec on handoff.
