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

## Optional remote dashboards

Service projects and alert destinations require operator provisioning.
No live dashboard or alert rule is claimed by this repository.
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
