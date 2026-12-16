# Proposal: Crash-Spike and Error-Rate Alerts (`sentry-alerts`)

## Why

GitHub issue `#17`: the only alert is the gate-failure issue on `main`
(`.github/workflows/gate-alert.yml`). Nothing alerts on crashes or error
spikes, and `docs/observability.md` only suggests alerts in prose. The Sentry
project itself is provisioned by `#16` (project `crust-desktop`, environment
`desktop`, release `crust@<version>`).

Sentry removed its legacy alert-rule API on 2026-08-17 (requests now get
`410`). An alert rule is now a metric **monitor** (a detector, which opens an
issue when its condition holds) plus an **alert** (a workflow, which notifies
when a connected monitor's issue fires). This change uses that API.

## What Changes

- **Monitors and alert as code (`crates/xtask`)**: a std-only `alerts`
  module defines two metric monitors, `Crust crash-free sessions drop` and
  `Crust error spike`, and one alert, `Crust alert notifications`, that posts
  their high-priority issues to a named Slack channel (default
  `#crust-alerts`). `cargo xtask sentry-alerts` renders the request bodies.
- **Apply script (`scripts/sentry-alerts`)**: `plan` prints the bodies;
  `apply` creates or updates them by name through Sentry's Monitors & Alerts
  API with an operator's token, never placing the token in argv or output,
  and connects the alert to the monitors.
- **Runbook**: `docs/runbooks/operations.md` gains a `Sentry alerts` section
  with response steps for each monitor, starting with opening a
  `type: incident` issue. Each monitor's description links its section, and a
  new `alerts` check in `cargo xtask check` fails when a section is missing.
- **Docs**: `docs/observability.md` points to the monitors instead of
  suggesting alerts.

## Affected Crates

- `xtask` only. `crust-core` and `crust-app` are unchanged.
- No new dependencies; no `Cargo.toml`, `Cargo.lock`, or `deny.toml` change.

## Out of Scope

- Creating the Sentry project, DSN, or Slack integration (`#16` and operator
  provisioning); this repository cannot create live monitors without
  credentials.
- A workflow that applies them automatically or relays Sentry notifications
  into GitHub issues (it would need a Sentry token in CI and a public
  receiver); the runbook's first step opens the `type: incident` issue.
- PostHog alerts, save-failure-rate alerts, and paging or on-call schedules.
- Any change to the paint feature set or to the telemetry the app sends.
