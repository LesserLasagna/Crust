# Privacy

Crust edits drawings locally. Network telemetry is **off by default**.
Opening, drawing, and saving work without telemetry or network access.
Crust does not automatically load `.env` files.

## Consent and configuration

Explicitly export `CRUST_TELEMETRY=1` (or enable the opt-in toggle under
`Edit -> Settings...` -> `Privacy & Telemetry`, which takes effect on the next
desktop launch) to opt in. Explicit `CRUST_TELEMETRY=0` or `CRUST_TELEMETRY=1`
environment variables always take precedence over the saved preference, and
WebAssembly builds never send outbound telemetry.
Sentry additionally requires `CRUST_SENTRY_DSN`. Product analytics additionally
requires `CRUST_POSTHOG_KEY` and `CRUST_ANALYTICS_PERCENT` above zero.
When `CRUST_TELEMETRY` is unset and no Settings opt-in is saved, or when an
explicit `CRUST_TELEMETRY` value is not `1` (including `0`, invalid strings, or
non-UTF-8 OS values), telemetry stays disabled even with credentials.
See [.env.example](.env.example) for names and defaults. Never commit credentials.

To opt out permanently after enabling saved consent in Settings, uncheck the
`Privacy & Telemetry` toggle, click **Save**, and restart Crust. To force
telemetry off for a single process without changing saved preferences, export
`CRUST_TELEMETRY=0` and restart (unsetting `CRUST_TELEMETRY` returns control to
the saved Settings preference).
Set the analytics percentage to `0` to disable only analytics. Rollout cohorts
use a random session identifier, not a persistent installation or user ID.

## Data sent when enabled

- PostHog: operation (`save`, `open`, `tool`), success, elapsed milliseconds,
  application version, and a random identifier regenerated every launch.
  Person profiles and GeoIP enrichment are explicitly disabled.
- Sentry: generic error events with operation and random session ID, release,
  sampled operation traces (10%) with their success status, operation counts and durations, sanitized
  activity logs, and release-health session outcomes.
- No drawing pixels, PNG bytes, filenames, file paths, error text, email,
  account identity, hostnames, or local variables are intentionally sent.
  Sentry's automatic device/context integrations and stack traces are disabled.
  Panic reports use a generic message, discarding the panic payload.
- Services necessarily receive the connecting IP address at the network layer.
  A proxy or hosting provider may retain access logs independently.
  The PostHog project provisioned by `scripts/posthog-provision` discards
  client IP data (`anonymize_ips`), so events are stored without it.

When the repository syncs Sentry errors to GitHub issues, an issue holds
only the error group ID, level, event count, first and last seen times, and
links back to Sentry. Event contents are never copied into GitHub.

Default analytics delivery is to PostHog's US ingestion service. Set
`CRUST_POSTHOG_HOST=https://eu.i.posthog.com` for an EU-hosted project.
Custom HTTPS collectors are supported. HTTP is accepted only for an explicit
IPv4 loopback address and port, for local testing.

## Local logs and retention

Structured JSON logs go to stderr. `CRUST_LOG` controls filtering. Home-directory
paths in tracing output are replaced with `~`, including fragmented writes.
Application instrumentation logs fixed operation names, never document paths
or error strings. Native runtime diagnostics outside tracing are not scrubbed.
Treat any diagnostic attachment as potentially private and review it first.

Crust stores no telemetry queue on disk. The analytics queue holds at most 32
messages, drops on overflow, and discards queued messages on shutdown after a
bounded flush attempt. Requests time out after two seconds. Three consecutive
failures open a circuit for 60 seconds; failed probes increase this to at most
five minutes. Telemetry failure never prevents document operations.

The configured service operator controls server-side retention and access.
Before distributing an opted-in configuration, the operator must set a retention
period, restrict project access, and publish contact/deletion procedures.
This repository defines the PostHog project and dashboard as code, does not
provision service accounts or hold credentials, and does not set retention or
access policies. The [Sentry project runbook](docs/runbooks/sentry.md) lists
the required project settings (data scrubbing on, IP address storage off) and
how to verify them with one test event.
Do not treat this document as a claim of regulatory certification.
