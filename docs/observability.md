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

Publishing a manual GitHub release runs the `release-notify.yml` workflow (and
automated `main` builds run the parallel `announce` and `deploy-web` jobs in
`.github/workflows/release.yml`, with `deploy-web` reusing
`.github/workflows/deploy-web.yml` via `workflow_call`), calling
`scripts/release-notify` with:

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
The PostHog project and its `Crust opt-in usage` dashboard are defined in code
and applied with `scripts/posthog-provision`; see the
[operations runbook](runbooks/operations.md#product-analytics-posthog).
Provision Sentry with the [Sentry project runbook](runbooks/sentry.md).
No other live dashboard or alert rule is claimed by this repository.

After enabling consent and configuring a project:

1. In Sentry, filter release `crust@<version>` and environment `desktop`.
2. Chart `crust.operations` by operation and success.
3. Chart p50/p95/p99 of `crust.operation.duration` in milliseconds.
4. Inspect sampled transactions named `open`, `save`, or `tool`.
5. Monitor release-health crash-free sessions and generic error issues.
   Use `session_id` to correlate errors within one launch.
6. In PostHog, open the `Crust opt-in usage` dashboard: tool usage and the
   save and open success rates. Do not enable person profiling or add
   document properties.

Alerts: gate failures on main open a GitHub issue
(`.github/workflows/gate-alert.yml`). Sentry monitors for a
crash-free-session drop and an error spike, and the alert that posts their
issues to the Slack channel `#crust-alerts`, are defined in
`crates/xtask/src/alerts.rs` and applied by an operator with
`scripts/sentry-alerts apply`; see the
[operations runbook](runbooks/operations.md#sentry-alerts) for setup and
response steps. Tune their thresholds from real baselines, in code. No
save-failure-rate alert is defined yet.

## Sentry errors become GitHub issues

`.github/workflows/sentry-issues.yml` runs `scripts/sentry-issues` hourly (and
on manual dispatch). For each unresolved error group in the Sentry project seen
in the last 24 hours, it opens one GitHub issue labelled `type: bug` and
`needs-triage`, titled `bug: Sentry error group <short id>`. Later events in
the same group update that issue's event count, last-seen time and latest-event
link instead of opening another; a closed issue is reopened when the group has
events after the close.

The issue holds only the group's short ID, level, event count, first and last
seen times, and links to the group and its latest event in Sentry. Titles,
culprits, messages, stack frames, tags and user data are never copied, so no
path or document data reaches GitHub. A hidden `sentry-issue: <id>` marker
in the body maps the group to its issue: keep it when editing the body.

Configure it once the Sentry project exists:

1. Create a Sentry auth token with `event:read` only. Store it as the
   repository secret `SENTRY_AUTH_TOKEN`.
2. Set the repository variables `SENTRY_ORG` and `SENTRY_PROJECT` to the
   slugs, and `SENTRY_BASE_URL` only for a self-hosted or regional origin
   (default `https://sentry.io`).
3. Run the workflow manually and confirm its summary line, for example
   `sentry-issues: 1 opened, 0 updated, 0 reopened, 0 unchanged, 0 skipped`.

Until the secret and both variables are set, the workflow skips with a notice.
Do not also enable a Sentry alert rule that creates GitHub issues: it copies
event titles and would duplicate these issues. `just test-sentry-issues` runs
the offline tests, which CI runs whenever the sync changes.

For slow editing, use a release build, fixed canvas dimensions, and the same
input sequence. Compare operation-duration distributions before profiling.
The devcontainer debug override supports host-side profiling when needed;
the normal gate retains its restricted capabilities.
