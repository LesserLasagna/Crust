# Proposal: Release Health Dashboard and Release Notifications (`release-health`)

## Why

GitHub issue `#18` (readiness signal `deployment_observability`, remaining
after `#11`): `docs/observability.md` describes what to chart by hand, but
there is no dashboard for release health and nothing announces a release
when it is published. Operators cannot compare releases at a glance, and
Sentry has no release markers to tie new errors to a release.

## What Changes

- **Dashboard as code**: add `docs/dashboards/release-health.json`, a Sentry
  dashboard with three widgets grouped by `release`: crash-free sessions,
  error count, and operation success rate. Add `scripts/sentry-dashboard` to
  create or update it through the Sentry API.
- **Telemetry (`crust-app`)**: set each operation transaction's status to
  `ok` or `internal_error` so Sentry can compute the success rate
  (`1 - failure_rate()`). No new data leaves the device: the success flag is
  already sent as a metric attribute.
- **Release notification**: add the `release-notify.yml` workflow,
  triggered by `release: published`, running `scripts/release-notify`. It
  creates a Sentry release `crust@<version>` with a `desktop` deploy marker
  when Sentry is configured, and posts a message to an incoming webhook
  (a chat channel) when one is configured; with neither, it emits a notice.
- **Tests**: `scripts/test-release-health` exercises the dashboard definition
  and both scripts offline with a stubbed `curl`; the workflow runs it on pull
  requests that touch these files.
- **Documentation**: `docs/observability.md` links the dashboard and explains
  provisioning and notification settings; the release runbook mentions the
  notification.

## Affected Crates

- `crust-app` (`src/telemetry.rs`) only. `crust-core` and `xtask` unchanged.
- No new dependencies; no `deny.toml` license impact.

## Out of Scope

- Provisioning the Sentry organization, project, tokens, or chat webhook;
  these are operator-owned secrets and variables.
- Alert rules (still chosen from real baselines, per `docs/observability.md`).
- PostHog dashboards; PostHog has no crash-free session data.
- Any change to the paint feature set.
