# telemetry Specification

## Purpose

Opt-in, content-free error tracking in `crust-app`: Sentry stays off unless the process consents and has a valid DSN, opted-in events carry only release, environment, and operation context, the DSN never enters the repository, and the Sentry project is provisioned by a documented, verifiable runbook.

## Requirements

### Requirement: Sentry Requires Explicit Consent and a Valid DSN
Crust SHALL build a Sentry client only when `CRUST_TELEMETRY` is exactly `1` and `CRUST_SENTRY_DSN` parses as a DSN. Any other consent value, a missing or malformed DSN, or a DSN without consent MUST leave Sentry disabled with no network traffic.

#### Scenario: DSN without consent
- GIVEN `CRUST_SENTRY_DSN` holds a valid DSN
- WHEN `CRUST_TELEMETRY` is missing, `0`, `true`, or ` 1`
- THEN `Config::sentry_options` returns `None`

#### Scenario: Malformed DSN with consent
- GIVEN `CRUST_TELEMETRY=1`
- WHEN `CRUST_SENTRY_DSN` is empty or not a DSN
- THEN `Config::sentry_options` returns `None`

#### Scenario: Consent and valid DSN
- GIVEN `CRUST_TELEMETRY=1` and a valid DSN
- WHEN the configuration is read
- THEN `Config::sentry_options` returns client options

### Requirement: Opted-In Error Event Content
An opted-in failure recorded through `Telemetry::record` SHALL reach the configured Sentry endpoint as exactly one error event with release `crust@<version>`, environment `desktop`, message `application failure`, and tag `operation`. No envelope MUST contain file paths, user, host, or document data.

#### Scenario: Failed open reaches a local Sentry endpoint
- GIVEN consent and a DSN pointing at a local endpoint
- WHEN an `Open` failure is recorded and telemetry is flushed and dropped
- THEN one event arrives with release `crust@<version>`, environment `desktop`, and `operation=open`
- AND the event has only the fields `environment`, `event_id`, `message`, `release`, `tags`, and `timestamp`, and only the tags `operation` and `session_id`
- AND no envelope contains the home directory, working directory, or crate path

### Requirement: Sentry DSN Stays Out of the Repository
The committed `.env.example` SHALL keep `CRUST_TELEMETRY=0` and an empty `CRUST_SENTRY_DSN`, and `just gate` MUST fail through `gitleaks` when a tracked file contains a Sentry DSN with a `sentry.io` ingest host.

#### Scenario: Template defaults
- GIVEN the repository `.env.example`
- WHEN it is parsed
- THEN `CRUST_TELEMETRY` is `0` and `CRUST_SENTRY_DSN` is empty

#### Scenario: Committed DSN
- GIVEN a file containing `https://<32 hex>@o1.ingest.sentry.io/1`
- WHEN `gitleaks` scans it with `.gitleaks.toml`
- THEN it reports a `sentry-dsn` finding

### Requirement: Documented Sentry Project Provisioning
`docs/runbooks/sentry.md` SHALL specify the Sentry project settings matching `PRIVACY.md` (data scrubber and default scrubbers on, IP address storage off, restricted access, retention), how the DSN is stored and given only to opted-in processes, and a live test-event procedure with the evidence to record.

#### Scenario: Operator provisions the project
- GIVEN an operator with Sentry organization access
- WHEN they follow `docs/runbooks/sentry.md`
- THEN the project has data scrubbing on and IP storage off
- AND one test event sent with `CRUST_TELEMETRY=1` is checked for release, operation, and no paths
