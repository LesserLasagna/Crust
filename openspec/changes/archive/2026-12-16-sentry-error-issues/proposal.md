# Proposal: Sentry Errors Become GitHub Issues (`sentry-error-issues`)

## Why

GitHub issue `#19`: errors captured by Sentry do not become tracked work. A
new error group stays visible only to whoever opens the Sentry dashboard, so
it never enters triage. The readiness report signal
`error_to_insight_pipeline` remains open after `#11`.

## What Changes

- **Sync script (`scripts/sentry-issues`)**: lists the unresolved Sentry
  error groups of the configured project seen within a lookback window and,
  for each group, opens one GitHub issue labelled `type: bug` and
  `needs-triage`, or updates the issue that already tracks the group. The
  issue links to the Sentry group and its latest event and is built only from
  validated identifiers, counts, levels and timestamps, so no user path or
  document data reaches GitHub.
- **Workflow (`.github/workflows/sentry-issues.yml`)**: runs the sync hourly
  and on manual dispatch when `SENTRY_AUTH_TOKEN`, `SENTRY_ORG` and
  `SENTRY_PROJECT` are configured, skipping with a notice otherwise; runs the
  offline test suite on pushes and pull requests that touch the sync.
- **Offline tests (`scripts/test-sentry-issues`)** with stubbed `curl` and
  `gh`, plus a `just test-sentry-issues` recipe.
- **Documentation**: `docs/observability.md`, `docs/runbooks/operations.md`
  and `PRIVACY.md` describe the pipeline, its configuration and what it
  copies.

## Affected Crates

- None. `crust-core`, `crust-app` and `xtask` are unchanged.
- No new Cargo dependencies; no `deny.toml` license impact. The sync uses
  `bash`, `curl`, `jq` and `gh`, all present on GitHub-hosted runners and in
  the devcontainer.

## Out of Scope

- Provisioning the Sentry project, its auth token, or repository secrets
  (operator work tracked separately; the workflow skips until configured).
- Sentry's own GitHub integration alert action, which copies event titles
  into issues; it must not be enabled alongside this sync.
- Closing GitHub issues when a Sentry group is resolved, assigning owners, or
  choosing a priority (triage does that).
- Any change to the paint feature set or to what the desktop app sends.
