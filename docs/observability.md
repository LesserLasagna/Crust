# Observability

## Local and CI signals

`CRUST_LOG=info` enables JSON stderr logs, including a session-start record.
Operation records use `operation`, `success`, and `duration_ms`.
See [privacy](../PRIVACY.md) before collecting or sharing logs.

The gate writes `.reports/timings.tsv`, JUnit XML, coverage output, and a
Markdown summary. CI attaches these to each run and adds the summary to the
run page. Compare the same runner class and cold/warm cache state before
calling a timing change a regression. Nextest retries expose flaky tests;
a flaky result is a defect even if a retry passes.

## Release health dashboard

The [release health dashboard](dashboards/release-health.json) is a Sentry
dashboard kept in this repository. For environment `desktop`, it shows per
release (`crust@<version>`):

- crash-free sessions (`crash_free_rate(session)`) and session count;
- error count (failed operations and crashes);
- operation success rate (`1 - failure_rate()`) and count for `open`,
  `save`, and `tool`, from sampled transactions whose status is `ok` or
  `internal_error`. Transactions from builds that predate the status carry
  none and count as successes.

Sentry projects and tokens require operator provisioning, so the repository
holds the definition, not a live instance. Create the dashboard, or update it
after changing the definition, with:

```sh
SENTRY_AUTH_TOKEN=... SENTRY_ORG=... scripts/sentry-dashboard
SENTRY_AUTH_TOKEN=... SENTRY_ORG=... SENTRY_DASHBOARD_ID=... scripts/sentry-dashboard
```

The token needs the `org:write` scope. `SENTRY_URL` selects a self-hosted
Sentry. The script prints the live dashboard URL. Pick the Crust project in
the dashboard's project filter; re-running with `SENTRY_DASHBOARD_ID` reapplies
the committed definition (`"filters": {}`), so re-apply any UI filter afterward.

## Release notifications

Publishing a GitHub release runs the `release-notify.yml` workflow,
which calls `scripts/release-notify` with:

| Setting | Kind | Effect |
| --- | --- | --- |
| `SENTRY_AUTH_TOKEN` | secret | needs `project:releases` (or `org:ci`); with `SENTRY_ORG` and `SENTRY_PROJECT`: create release `crust@<version>` and a `desktop` deploy marker |
| `SENTRY_ORG`, `SENTRY_PROJECT`, `SENTRY_URL` | variables | Sentry organization, project slug, optional base URL |
| `RELEASE_WEBHOOK_URL` | secret | post `Crust <tag> released: <url>` to a Slack- or Discord-compatible incoming webhook |

Set all three Sentry settings or none; a partial set fails the run. With no
settings, the run emits a notice and sends nothing. The markers let Sentry tie
new errors and crash-free sessions to the release. `scripts/test-release-health`
tests the dashboard definition and both scripts offline.

## Other remote charts

Service projects and alert destinations require operator provisioning.
Provision Sentry with the [Sentry project runbook](runbooks/sentry.md).

After enabling consent and configuring a project:

1. In Sentry, filter release `crust@<version>` and environment `desktop`.
2. Chart `crust.operations` by operation and success.
3. Chart p50/p95/p99 of `crust.operation.duration` in milliseconds.
4. Inspect sampled transactions named `open`, `save`, or `tool`.
5. Monitor release-health crash-free sessions and generic error issues.
   Use `session_id` to correlate errors within one launch.
6. In PostHog, chart `open`, `save`, and `tool` events by release and success.
   Do not enable person profiling or add document properties.

Alerts: gate failures on main open a GitHub issue
(`.github/workflows/gate-alert.yml`). Sentry monitors for a
crash-free-session drop and an error spike, and the alert that posts their
issues to the Slack channel `#crust-alerts`, are defined in
`crates/xtask/src/alerts.rs` and applied by an operator with
`scripts/sentry-alerts apply`; see the
[operations runbook](runbooks/operations.md#sentry-alerts) for setup and
response steps. Tune their thresholds from real baselines, in code. No
save-failure-rate alert is defined yet.

For slow editing, use a release build, fixed canvas dimensions, and the same
input sequence. Compare operation-duration distributions before profiling.
The devcontainer debug override supports host-side profiling when needed;
the normal gate retains its restricted capabilities.
