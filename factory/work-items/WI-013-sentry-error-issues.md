# WI-013: Sentry Errors Become GitHub Issues

- **Status**: `in-progress`
- **GitHub Issue**: `#19` (`feat(telemetry): turn new Sentry errors into GitHub issues`)
- **OpenSpec Change**: [`openspec/changes/sentry-error-issues/`](../../openspec/changes/sentry-error-issues/proposal.md)
- **Area**: `scripts/`, `.github/workflows/`, `docs/`, `PRIVACY.md`, `justfile`
- **Target Branch**: `feat/issue-19-sentry-error-issues`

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
- [ ] `scripts/factory-intake sentry-error-issues` exits `0`.
- [ ] `scripts/sentry-issues` opens one issue per new error group with labels `type: bug` and `needs-triage` (offline test).
- [ ] Issues link to the Sentry group and latest event and contain no user paths or document data (offline test with a private path in every free-text field).
- [ ] Duplicate events update the existing issue; unchanged groups make no call; a closed issue reopens only for newer events (offline tests).
- [ ] `.github/workflows/sentry-issues.yml` runs the sync hourly when configured and the offline tests on relevant pushes and pull requests.
- [ ] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [ ] OpenSpec change archived into the `error-insight` living spec on handoff.
