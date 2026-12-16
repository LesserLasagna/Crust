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

After enabling consent and configuring a project:

1. In Sentry, filter release `crust@<version>` and environment `desktop`.
2. Chart `crust.operations` by operation and success.
3. Chart p50/p95/p99 of `crust.operation.duration` in milliseconds.
4. Inspect sampled transactions named `open`, `save`, or `tool`.
5. Monitor release-health crash-free sessions and generic error issues.
   Use `session_id` to correlate errors within one launch.
6. In PostHog, chart `open`, `save`, and `tool` events by release and success.
   Do not enable person profiling or add document properties.

Suggested initial alerts: gate failures on main (automated GitHub issue),
new Sentry error groups (automated GitHub issue, below), a sustained drop in crash-free
sessions, and a save-failure rate above the prior release. Choose minimum
event counts and thresholds from real baselines before enabling alerts.
Provider alert rules are not installed automatically.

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
