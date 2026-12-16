# WI-013: Release Health Dashboard and Release Notifications

- **Status**: `done`
- **GitHub Issue**: `#18` (`chore(telemetry): add release health dashboard and release notifications`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-16-release-health/`](../../openspec/changes/archive/2026-12-16-release-health/proposal.md); requirements synced into [`openspec/specs/release-observability/spec.md`](../../openspec/specs/release-observability/spec.md)
- **Area**: `crates/crust-app/` (telemetry), `docs/`, `.github/workflows/`, `scripts/`
- **Target Branch**: `feat/issue-18-release-health`
- **Scorers**: `code-quality`: `approve` (`0.9`), `spec-conformance`: `approve` (`0.9`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake release-health
```

## Scope
A Sentry dashboard definition kept in the repository shows crash-free
sessions, error count, and operation success rate per release; a script
provisions it; publishing a GitHub release creates Sentry release and deploy
markers and posts a channel notification when configured; and
`docs/observability.md` links the dashboard.

## Acceptance Criteria
- [x] `scripts/factory-intake release-health` exits `0`.
- [x] Each operation transaction carries status `ok` on success and `internal_error` on failure, with a unit test for both.
- [x] `docs/dashboards/release-health.json` defines widgets for crash-free sessions, error count, and operation success rate, each grouped by `release`; `scripts/sentry-dashboard` creates or updates it.
- [ ] Pending maintainer (the pipeline token cannot push workflow files; the file is in the pull request description): the `release-notify.yml` workflow runs `scripts/release-notify` when a release is published: Sentry release and deploy markers for `crust@<version>` and a webhook message, each when configured; a notice when neither is.
- [x] `scripts/test-release-health` covers the dashboard definition, both scripts, invalid tags, partial configuration, and HTTP failure offline.
- [x] `docs/observability.md` links the dashboard; `docs/runbooks/operations.md` mentions the notification.
- [x] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [x] OpenSpec change archived into the `release-observability` living spec on handoff.
