# Design: Release Health Dashboard and Release Notifications (`release-health`)

## Release identity

The app reports release `crust@<CARGO_PKG_VERSION>` and environment
`desktop` (`crates/crust-app/src/telemetry.rs`). A release tag is
`v<version>` (`.github/workflows/release.yml` enforces it matches the
workspace version). The notifier maps tag `vX.Y.Z[-pre]` to Sentry release
`crust@X.Y.Z[-pre]`, so dashboard rows, markers, and events share one key. A
tag that does not match `^v[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.+-]+)?$` is
rejected before any request.

## Telemetry change

`Telemetry::record` already starts and finishes one transaction per operation
(`op` `desktop.operation`, name `open`, `save`, or `tool`). The Sentry part of
`record` moves into a private `record_sentry(event, success, elapsed)`, run
inside the session hub, which also sets the transaction status before
finishing it:

| `success` | status |
| --- | --- |
| `true` | `SpanStatus::Ok` (`ok`) |
| `false` | `SpanStatus::InternalError` (`internal_error`) |

Sentry's `failure_rate()` counts every status except `ok`, `cancelled`, and
`unknown` as a failure, so success rate is `1 - failure_rate()`. Transactions
are sampled at 10%, so the rate is an unbiased estimate. Transactions from
releases before this change carry no status and count as successes.

## Dashboard (`docs/dashboards/release-health.json`)

Body of Sentry's `POST /api/0/organizations/{org}/dashboards/`. Dashboard
filters: environment `desktop`, period `30d`. Widgets (all `table`):

| Title | `widgetType` | aggregates | columns | conditions |
| --- | --- | --- | --- | --- |
| Crash-free sessions by release | `metrics` | `crash_free_rate(session)`, `sum(session)` | `release` | none |
| Errors by release | `error-events` | `count()` | `release` | none |
| Operation success rate by release | `transaction-like` | `count()`, `failure_rate()`, `equation\|1 - failure_rate()` | `release`, `transaction` | `transaction.op:desktop.operation` |

## Provisioning (`scripts/sentry-dashboard`)

Environment: `SENTRY_AUTH_TOKEN`, `SENTRY_ORG` (required),
`SENTRY_DASHBOARD_ID` (optional: update instead of create), `SENTRY_URL`
(default `https://sentry.io`), `RELEASE_HEALTH_DASHBOARD` (default the
committed file). It sends the definition with `POST` (create) or `PUT`
(update) and prints the dashboard URL
`<SENTRY_URL>/organizations/<org>/dashboard/<id>/` from the response `id`.
Missing required settings, an unreadable definition, an HTTP failure, or a
response without `id` exit `1`.

## Notification (`scripts/release-notify`)

Environment: `RELEASE_TAG` and `RELEASE_URL` (required, from the release
event); Sentry markers when `SENTRY_AUTH_TOKEN`, `SENTRY_ORG`, and
`SENTRY_PROJECT` are all set; a webhook message when `RELEASE_WEBHOOK_URL`
is set; `GITHUB_STEP_SUMMARY` receives one line per action taken.

1. Validate the tag; derive the version.
2. Sentry: some but not all three settings set is a configuration error
   (exit `1`). With all three: `POST /api/0/organizations/<org>/releases/`
   with `{"version", "projects": [<project>], "url"}`, then
   `POST .../releases/<url-encoded version>/deploys/` with
   `{"environment": "desktop", "name": <tag>, "url"}`.
3. Webhook: `POST` `{"text": msg, "content": msg}` (Slack- and
   Discord-compatible incoming webhooks), msg
   `Crust <tag> released: <url>`.
4. Neither configured: a `::notice::` line, exit `0`.

`curl` runs with `--fail-with-body`, `--max-time 30`, and `--retry 2`; the
URL and the `Authorization` header are passed through `curl --config -`
(stdin), never on the command line, so secrets stay out of process lists.
Bodies are built with `jq`.

## Workflow (`release-notify.yml`)

- `release: types: [published]`: job `notify` checks out the tag with
  `persist-credentials: false` and runs `scripts/release-notify` with
  secrets `SENTRY_AUTH_TOKEN` and `RELEASE_WEBHOOK_URL`, variables
  `SENTRY_ORG`, `SENTRY_PROJECT`, and `SENTRY_URL`. Permission:
  `contents: read`.
- `pull_request` limited to the dashboard, the scripts, and the workflow:
  job `test` runs `scripts/test-release-health`.

Publishing a draft (the release runbook's last step) fires `published`.

## Edge Cases and Tests

- Rust unit test: the captured transaction for a successful operation has
  status `ok` and for a failed one `internal_error`.
- Shell test (`scripts/test-release-health`, stubbed `curl` recording its
  config and body to files beside it):
  - the dashboard has the three widgets, each grouped by `release`, with the
    aggregates above;
  - `docs/observability.md` links the dashboard file;
  - notify with nothing configured: notice, no request, exit `0`;
  - notify with Sentry: release then deploy request, version
    `crust@1.2.3`, environment `desktop`, token not in argv;
  - notify with webhook: one request whose text names the tag and URL;
  - invalid tag and partial Sentry settings: exit `1`, no request;
  - HTTP failure: exit non-zero;
  - dashboard create (POST), update (PUT with id), missing settings, and a
    response without `id`.
