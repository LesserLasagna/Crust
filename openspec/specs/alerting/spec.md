# alerting Specification

## Purpose

Crash and error alerting for opted-in Crust telemetry: Sentry metric monitors for a crash-free-session drop and an error spike, and the alert that posts their issues to a named Slack channel, are defined in the repository, applied idempotently by an operator, and linked to response steps in the operations runbook that `cargo xtask check` keeps in sync.

## Requirements

### Requirement: Crash and Error Monitors as Code
`cargo xtask sentry-alerts` SHALL render two Sentry metric monitors for the configured project and environment: `Crust crash-free sessions drop`, opening a high-priority issue when the hourly crash-free session rate is below 98% and resolving at 99%, and `Crust error spike`, opening one when hourly error events exceed 200% of the same hour a day earlier.

#### Scenario: Monitors render with default target
- GIVEN `cargo xtask sentry-alerts --integration-id 42`
- WHEN it runs
- THEN it prints two `metric_issue` monitor bodies for environment `desktop` with a 3600-second window
- AND the crash monitor uses dataset `metrics` with conditions `lt 98` at priority `75` and `gte 99` resolving
- AND the spike monitor counts `default` and `error` events with `comparisonDelta` `86400` and conditions `gt 200` and `lte 200`

#### Scenario: Invalid options
- GIVEN a missing, zero, or non-numeric `--integration-id`, an unknown or repeated flag, an empty value, or a channel not starting with `#`
- WHEN `cargo xtask sentry-alerts` runs
- THEN it prints the error and usage and exits `1` without printing a body

### Requirement: Alerts Reach a Named Channel
`cargo xtask sentry-alerts` SHALL also render one alert, `Crust alert notifications`, whose only action posts to the named Slack channel through Sentry's Slack integration, `#crust-alerts` unless `--channel` names another, when a connected monitor's issue reaches or de-escalates from high priority.

#### Scenario: Default channel
- GIVEN integration id `42`
- WHEN the alert renders
- THEN it has one Slack action with integration `42` and target `crust-alerts`, filtered on `issue_priority_greater_or_equal` and `issue_priority_deescalating` at `75`

#### Scenario: Custom channel
- GIVEN `--channel #ops`
- WHEN the alert renders
- THEN its action targets `ops`

### Requirement: Idempotent Apply
`scripts/sentry-alerts apply` SHALL update the monitor or alert with each rendered name and create missing ones, then connect the alert to the monitor ids. It MUST keep the token out of argv and output, and MUST stop non-zero before any write when credentials are missing, a list has another page, or a name is duplicated, and at the first rejected write.

#### Scenario: Update one, create one
- GIVEN the project lists monitor `Crust crash-free sessions drop` with id `7` and the organization lists the alert with id `5`
- WHEN `scripts/sentry-alerts apply` runs
- THEN it sends PUT to `detectors/7/`, POST for `Crust error spike`, and PUT to `workflows/5/` with `detectorIds` holding `7` and the new id
- AND no curl argument or output line contains the token

#### Scenario: Missing token
- GIVEN `SENTRY_AUTH_TOKEN` is unset
- WHEN `scripts/sentry-alerts apply` runs
- THEN it exits `2` without contacting Sentry

#### Scenario: Unsafe list or rejected write
- GIVEN a list reports another page or holds a duplicate name, or Sentry rejects a write
- WHEN `scripts/sentry-alerts apply` runs
- THEN it exits non-zero and sends no further write

### Requirement: Runbook Links Each Monitor
`docs/runbooks/operations.md` SHALL hold a section per monitor that names it and lists numbered response steps starting with opening a `type: incident` issue, each monitor's description MUST link that section, and `cargo xtask check` MUST report an `alerts` finding for a missing runbook, section, monitor name, or steps.

#### Scenario: Description links the runbook
- GIVEN the rendered `Crust error spike` monitor
- WHEN its description is read
- THEN it links the `#error-spike` section of the operations runbook

#### Scenario: Missing section fails the check
- GIVEN a runbook without a `### Error spike` section
- WHEN `cargo xtask check` runs
- THEN it reports an `alerts` finding naming `Crust error spike`
