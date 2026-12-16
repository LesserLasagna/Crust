# release-observability Specification

## Purpose

Defines Crust's release observability: the release health dashboard kept as code (crash-free sessions, error count, and operation success rate per release), the operation transaction status it relies on, and the notification and Sentry markers sent when a release is published.

## Requirements

### Requirement: Release Health Dashboard
The repository SHALL keep a Sentry dashboard definition at `docs/dashboards/release-health.json` with widgets for crash-free sessions, error count, and operation success rate, each grouped by `release` for environment `desktop`, and `scripts/sentry-dashboard` MUST create or update it through the Sentry API.

#### Scenario: Dashboard groups every signal by release
- GIVEN the committed dashboard definition
- WHEN `scripts/test-release-health` inspects it
- THEN it finds `crash_free_rate(session)`, error `count()`, and `1 - failure_rate()` widgets whose columns include `release`

#### Scenario: Operator provisions the dashboard
- GIVEN `SENTRY_AUTH_TOKEN` and `SENTRY_ORG` are set
- WHEN the operator runs `scripts/sentry-dashboard`
- THEN it creates the dashboard (or updates `SENTRY_DASHBOARD_ID`) and prints its URL, and exits `1` when a setting is missing or the request fails

### Requirement: Operation Success Status
Each operation transaction SHALL carry status `ok` when the operation succeeded and `internal_error` when it failed, so the dashboard can compute the success rate, and it MUST NOT add any other attribute or content to the transaction.

#### Scenario: Status follows the operation result
- GIVEN consented telemetry with a Sentry DSN
- WHEN a successful and a failed operation are recorded
- THEN their transactions have status `ok` and `internal_error`

### Requirement: Release Publication Notification
Publishing a GitHub release SHALL run `scripts/release-notify`, which MUST create Sentry release `crust@<version>` with a `desktop` deploy marker when Sentry is configured and post the tag and URL to `RELEASE_WEBHOOK_URL` when set, emit a notice when neither is set, and fail on an invalid tag, partial Sentry settings, or a failed request.

#### Scenario: Release publication creates markers and a message
- GIVEN Sentry settings and a webhook are configured
- WHEN release `v1.2.3` is published
- THEN Sentry receives release `crust@1.2.3` and a `desktop` deploy, and the webhook receives a message naming `v1.2.3` and its URL

#### Scenario: Unconfigured notification skips cleanly
- GIVEN no Sentry settings and no webhook
- WHEN a release is published
- THEN the workflow emits a notice, sends no request, and succeeds

#### Scenario: Misconfiguration fails loudly
- GIVEN an invalid tag, only some Sentry settings, or a request that fails
- WHEN `scripts/release-notify` runs
- THEN it exits non-zero

### Requirement: Dashboard Documentation
`docs/observability.md` SHALL link the dashboard definition and explain how to provision it and configure release notifications.

#### Scenario: Operator finds the dashboard
- GIVEN an operator reading `docs/observability.md`
- WHEN they look for release health
- THEN the page links `docs/dashboards/release-health.json` and names the provisioning script and notification settings
