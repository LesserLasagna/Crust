# Proposal: Sentry Project Provisioning for Opt-In Error Tracking (`sentry-error-tracking`)

## Why

GitHub issue `#16`: Sentry is wired into `crust-app` (`#11`), but no Sentry
project or DSN exists, so no error ever arrives. Provisioning happens in the
Sentry organization, outside this repository, yet the repository must say
exactly how to do it so that the project matches `PRIVACY.md`, keep the DSN
out of git and out of builds that did not opt in, and prove what one opted-in
error event contains.

## What Changes

- **Runbook (`docs/runbooks/sentry.md`)**: project creation, the required
  Security & Privacy settings (data scrubber and default scrubbers on, IP
  address storage off, no extra PII), access and retention, DSN storage and
  distribution, the live test-event procedure, and the evidence to record on
  the issue. `PRIVACY.md`, `docs/observability.md`, and
  `docs/runbooks/operations.md` link to it.
- **Secret scanning (`.gitleaks.toml`)**: a `sentry-dsn` rule so a Sentry DSN
  with a real ingest host fails `just gate` and the pre-commit hook.
- **Tests (`crates/crust-app/tests/telemetry.rs`)**:
  - an end-to-end test sending one failure through `Telemetry::record` to a
    local Sentry endpoint and checking release, operation, environment, and
    the absence of paths, user, and host data in every envelope;
  - a test that a valid DSN without exact consent, or an invalid DSN with
    consent, builds no Sentry client;
  - a test that `.env.example` keeps telemetry off and the DSN empty.

## Affected Crates

- `crust-app` tests only; shipping code is unchanged because the existing
  consent and scrubbing logic already meets the requirements (the new tests
  pin it). `crust-core` is unchanged.
- No new dependencies; no `deny.toml` license impact.

## Out of Scope

- Creating the Sentry project, storing the DSN, and sending the live test
  event: they need Sentry organization access and are operator steps.
- Embedding a DSN in release builds or CI: the DSN stays a runtime setting.
- Alert rules, dashboards, PostHog provisioning, and any paint feature change.
