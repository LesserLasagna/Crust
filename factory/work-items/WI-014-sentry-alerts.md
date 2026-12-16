# WI-014: Crash-Spike and Error-Rate Alerts

- **Status**: `done`
- **GitHub Issue**: `#17` (`chore(telemetry): add crash-spike and error-rate alerts`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-16-sentry-alerts/`](../../openspec/changes/archive/2026-12-16-sentry-alerts/proposal.md); requirements synced into [`openspec/specs/alerting/spec.md`](../../openspec/specs/alerting/spec.md)
- **Area**: `crates/xtask/`, `scripts/`, `docs/`
- **Target Branch**: `feat/issue-17-sentry-alerts`
- **Scorers**: `code-quality`: `approve` (`1.0`), `spec-conformance`: `approve` (`0.9`)
- **Depends on**: `#16` (Sentry project `crust-desktop`; draft PR #44, which uses work item WI-013)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake sentry-alerts
```

## Scope
Sentry metric monitors for a crash-free-session drop and an error spike, and
the alert that posts their issues to the named Slack channel `#crust-alerts`,
live in the repository as code (`cargo xtask sentry-alerts`). An operator
applies them idempotently with `scripts/sentry-alerts apply`.
`docs/runbooks/operations.md` holds the response steps for each monitor,
which the monitor's description links and `cargo xtask check` keeps in sync.
Sentry removed its legacy alert-rule API on 2026-08-17, so "alert rule" here
means a monitor plus its alert.

## Acceptance Criteria
- [x] `scripts/factory-intake sentry-alerts` exits `0`.
- [x] `cargo xtask sentry-alerts` renders the `Crust crash-free sessions drop` and `Crust error spike` monitors and the `Crust alert notifications` alert; unit tests cover their content and every option error.
- [x] The alert's only action posts to the named Slack channel (default `#crust-alerts`).
- [x] `scripts/sentry-alerts apply` updates by name, creates what is missing, connects the alert to the monitors, keeps the token out of argv and output, and stops on missing credentials, a paginated list, a duplicate name, or an API error; integration tests drive it against a fake Sentry.
- [x] `docs/runbooks/operations.md` has a response section for each monitor, starting with opening a `type: incident` issue; `cargo xtask check` reports an `alerts` finding when a section is missing.
- [x] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [x] OpenSpec change archived into the `alerting` living spec on handoff.

## Not Verifiable From the Repository
Creating the monitors and alert in Sentry needs organization access, the `#16`
project, and a Slack integration. The operator runs
`scripts/sentry-alerts apply` and records the result on the issue, as
`docs/runbooks/operations.md` describes. Sentry's API reference documents
error-count monitors but no crash-rate data source example; the crash
monitor reuses the crash-rate query that legacy rules used and is unverified
until the first apply.
