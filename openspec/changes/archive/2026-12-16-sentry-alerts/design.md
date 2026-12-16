# Design: Crash-Spike and Error-Rate Alerts (`sentry-alerts`)

## Sentry model

Sentry's Monitors & Alerts API (the legacy `alert-rules` endpoints were
removed on 2026-08-17):

- a **monitor** (`POST /api/0/organizations/{org}/projects/{project}/detectors/`,
  `PUT /api/0/organizations/{org}/detectors/{id}/`) evaluates one metric and
  opens, escalates, or resolves a metric issue through its condition group;
- an **alert** (`POST /api/0/organizations/{org}/workflows/`,
  `PUT .../workflows/{id}/`) is connected to monitors by `detectorIds` and
  runs actions when their issues match its filters.

## Monitors (`crates/xtask/src/alerts.rs`)

Both are `metric_issue` monitors on environment `desktop`, window `3600` s.

| Field | `Crust crash-free sessions drop` | `Crust error spike` |
| --- | --- | --- |
| `dataset` / `queryType` | `metrics` / `2` (crash rate) | `events` / `0` (errors) |
| `aggregate` | `percentage(sessions_crashed, sessions) AS _crash_rate_alert_aggregate` | `count()` |
| `eventTypes` | none | `["default", "error"]` |
| `config` | `{"detectionType":"static"}` | `{"detectionType":"percent","comparisonDelta":86400}` |
| fire (priority `75`) | `lt 98` (crash-free rate, percent) | `gt 200` (current hour as a percent of the same hour a day earlier) |
| resolve (`0`) | `gte 99` | `lte 200` |
| runbook heading | `Crash-free sessions drop` | `Error spike` |

Sentry evaluates the crash-rate aggregate as the crash-free session rate.
Crust reports failures as message events, which Sentry types `default`, so
the error monitor counts both `default` and `error`. Thresholds are starting
values that the runbook tells the operator to tune in code.

Each monitor body: `name`, `type: metric_issue`, `description`
(`Response steps: <runbook URL>#<anchor>`), `enabled: true`, one
`dataSources` entry (`aggregate`, `dataset`, `environment`, optional
`eventTypes`, `query: ""`, `queryType`, `timeWindow`), `conditionGroup`
(`logicType: any`, the fire and resolve conditions), and `config`.

## Alert

`Crust alert notifications`: `enabled`, `environment`, `config.frequency: 60`
(minutes), `detectorIds` (empty when rendered; the script fills in the
monitor ids), `triggers: {logicType: any-short, conditions: []}`, and one
action filter (`logicType: any`, conditions
`issue_priority_greater_or_equal 75` and `issue_priority_deescalating 75`)
with one Slack action: `{"type":"slack","integrationId":"<id>","data":{},
"config":{"targetType":"specific","targetIdentifier":"",
"targetDisplay":"<channel without #>"},"status":"active"}`.

## Public API

```rust
pub const MONITORS: [Monitor; 2];
pub const ALERT_NAME: &str;            // "Crust alert notifications"
pub const ALERT_FREQUENCY_MINUTES: u32; // 60
pub struct Monitor { name, runbook_heading, dataset, aggregate, query_type, event_types,
    time_window_seconds, direction: Direction, threshold, resolve, comparison_delta_seconds }
pub enum Direction { Above, Below }
pub struct Target { project, environment, channel, integration_id: u64 }
impl Target { pub fn from_args(args: &[String]) -> Result<Self, String>; }
pub fn anchor(heading: &str) -> String;
pub fn runbook_url(monitor: &Monitor) -> String;
pub fn render_monitor(monitor: &Monitor, target: &Target) -> String;
pub fn render_alert(target: &Target) -> String;
pub fn check(root: &Path, files: &[PathBuf]) -> io::Result<Vec<Finding>>;
```

`Target::from_args` accepts `--integration-id N` (required, positive integer),
`--project SLUG` (default `crust-desktop`), `--environment NAME` (default
`desktop`) and `--channel NAME` (default `#crust-alerts`, must start with `#`).
A missing or empty value, an unknown flag, a repeated flag, or a non-numeric
or zero id is an error message.

## Command

`cargo xtask sentry-alerts OPTIONS` prints one JSON body per line, the
monitors then the alert, and exits 0; an option error prints the message and
the usage line and exits 1.

## Runbook check

`cargo xtask check` gains the `alerts` check: `docs/runbooks/operations.md`
must exist, and for each monitor contain a `### <runbook heading>` section
(ending at the next heading of level 3 or less) that names the monitor in
backticks and has at least one numbered step.

## Apply script (`scripts/sentry-alerts`)

`plan` prints the bodies. `apply` requires `SENTRY_ORG` and
`SENTRY_AUTH_TOKEN` (exit 2 before any request when missing), writes the
`Authorization` header to a mode-600 file in a private temporary directory
removed on exit, and passes it with `--header @file`. It lists the project's
monitors (`detectors/?project=<slug>&per_page=100`, `metric_issue` only) and
the organization's alerts (`workflows/?per_page=100`), aborting when a list
is not an array or its `Link` header reports another page, and resolves every
name to at most one id, aborting on duplicates, before writing anything. Then
it PUTs or POSTs each monitor, sets the alert's `detectorIds` to the
resulting ids, and PUTs or POSTs the alert, stopping at the first rejected
write (`curl --fail-with-body`, the response printed to stderr).
Configuration: `SENTRY_SLACK_INTEGRATION_ID` (required), `SENTRY_PROJECT`,
`SENTRY_ENVIRONMENT`, `SENTRY_ALERT_CHANNEL`, `SENTRY_URL`
(default `https://sentry.io`).

## Edge Cases and Tests

- Unit (`alerts.rs`): monitor fields and thresholds, the exact rendered spike
  monitor and alert, the crash monitor's hysteresis and custom target,
  escaping, anchors, every option error, and each runbook-check finding,
  including a sub-heading that must not end a section.
- `main.rs`: `sentry-alerts` output order and an option error.
- Integration (`crates/xtask/tests/sentry_alerts.rs`, fake `cargo` and `curl`
  installed with `install`, every wait bounded): update plus create with the
  alert connected to both ids, an empty organization, token absent from argv
  and output and its file removed, missing credentials, a paginated list of
  either kind, duplicate monitor or alert names, a rejected write, a non-array
  list, `plan` without requests, and an unknown command.
- `repository_passes_its_own_checks` proves the real runbook passes.
