# product-analytics Specification

## Purpose

Defines how Crust's PostHog project and opt-in usage dashboard are provisioned as code with client IP data discarded, how provisioning keeps the personal API key secret, and how the analytics rollout keeps a named owner and an enforced review date.

## Requirements

### Requirement: Privacy-Preserving PostHog Project
`scripts/posthog-provision apply` SHALL create or reuse the PostHog project named `Crust`, set `anonymize_ips` to `true` before writing anything else, and MUST exit non-zero without creating dashboards when the response does not confirm that client IP data is discarded.

#### Scenario: First provisioning creates the project with IP capture off
- GIVEN an organization without a `Crust` project and a valid personal API key
- WHEN `scripts/posthog-provision apply` runs with `POSTHOG_ORG_ID`
- THEN it creates the `Crust` project, patches it with `{"anonymize_ips":true}`, and only then creates the dashboard

#### Scenario: IP capture cannot be disabled
- GIVEN a project whose settings response still reports `anonymize_ips: false`
- WHEN `scripts/posthog-provision apply` runs
- THEN it exits `1` and makes no dashboard or insight request

### Requirement: Opt-in Usage Dashboard
Provisioning SHALL create or update the dashboard `Crust opt-in usage` with the insights `Tool usage` (tool events and sessions), `Save success rate` and `Open success rate` (successful over all events, in percent), matching existing dashboards and insights by name so reruns update instead of duplicating.

#### Scenario: Rerun updates in place
- GIVEN the project, dashboard and a `Tool usage` insight already exist
- WHEN `scripts/posthog-provision apply` runs again
- THEN it patches the dashboard and the existing insight, creates only the missing insights, and creates no project

#### Scenario: Success rate query
- GIVEN the rendered plan from `cargo xtask posthog`
- WHEN the `Save success rate` insight is read
- THEN its query divides `save` events filtered on `success` = `true` by all `save` events with formula `A / B * 100`

### Requirement: Credential Handling
The provisioning script MUST pass the personal API key only through curl's stdin configuration, never in arguments or output, SHALL reject a missing key, a non-numeric project ID, missing project and organization IDs, or a non-HTTPS API host with exit `2` before any request, and `plan` MUST make no network request.

#### Scenario: Plan needs no credentials
- GIVEN no PostHog environment variables
- WHEN `scripts/posthog-provision plan` runs
- THEN it prints the plan JSON and exits `0` without calling curl

#### Scenario: Insecure host rejected
- GIVEN `POSTHOG_API_HOST=http://posthog.example`
- WHEN `scripts/posthog-provision apply` runs
- THEN it exits `2` before any request

### Requirement: Rollout Ownership and Review
Every flag in `crates/crust-app/src/flags.rs` SHALL declare an `owner` GitHub handle and a `review` date on or before its expiry, and `cargo xtask check` MUST report a `flags` finding for a missing owner, a missing review date, a review date in the past, or a review date after expiry.

#### Scenario: Analytics rollout has an owner
- GIVEN the `Analytics` flag controlled by `CRUST_ANALYTICS_PERCENT` with expiry `2027-06-30`
- WHEN `cargo xtask check` runs on the repository
- THEN it finds owner `@LesserLasagna` and review date `2027-03-31` and reports no `flags` finding

#### Scenario: Overdue review fails the gate
- GIVEN a flag whose review date is before today
- WHEN `cargo xtask check` runs
- THEN it reports that the review was due and exits `1`

### Requirement: Dashboard Event Drift
`cargo xtask check` SHALL report a `posthog` finding for every dashboard insight event that the `crust-app` telemetry event vocabulary does not emit.

#### Scenario: Renamed event
- GIVEN a telemetry vocabulary without a `=> "open"` arm
- WHEN `cargo xtask check` runs
- THEN it reports a `posthog` finding naming the `open` event
