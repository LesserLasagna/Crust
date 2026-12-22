# telemetry Specification

## Purpose

Opt-in, content-free error tracking in `crust-app`: Sentry stays off unless the process consents and has a valid DSN, opted-in events carry only release, environment, and operation context, the DSN never enters the repository, and the Sentry project is provisioned by a documented, verifiable runbook.

## Surface Parity

- `desktop-only:` outbound Sentry error tracking and PostHog product analytics run exclusively in the native desktop `crust-app` process when explicitly consented via `CRUST_TELEMETRY=1` or persisted desktop `telemetry_opt_in: true` (with `CRUST_TELEMETRY` always taking precedence). WebAssembly (`wasm32`) builds compile telemetry recording to a no-op with zero outbound network calls (`connect-src 'self'`), and `crust-cli` / `openapi/crust-api.yaml` / `crust-mcp` emit no outbound telemetry.

## Requirements

### Requirement: Sentry Requires Explicit Consent and a Valid DSN
Crust SHALL build a Sentry client only when `CRUST_SENTRY_DSN` parses as a DSN and explicit consent holds: `CRUST_TELEMETRY=1` enables consent, any other set `CRUST_TELEMETRY` value (including `0`, invalid strings, or non-UTF-8 OS values) disables consent, and when `CRUST_TELEMETRY` is unset only a persisted desktop `telemetry_opt_in: true` preference (default `false`) enables consent. WebAssembly builds MUST never enable outbound telemetry.

#### Scenario: DSN without consent
- GIVEN `CRUST_SENTRY_DSN` holds a valid DSN and `telemetry_opt_in` is `false`
- WHEN `CRUST_TELEMETRY` is missing, `0`, `true`, or ` 1`
- THEN `Config::sentry_options` returns `None`

#### Scenario: Persisted opt-in with CRUST_TELEMETRY precedence
- GIVEN `CRUST_SENTRY_DSN` holds a valid DSN and persisted desktop preference `telemetry_opt_in` is `true`
- WHEN `CRUST_TELEMETRY` is unset vs explicitly set to `0` or an invalid/non-UTF-8 value
- THEN unset `CRUST_TELEMETRY` enables consent and returns client options, while explicit `0` or any non-`1` / non-UTF-8 value overrides persisted opt-in and returns `None`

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
