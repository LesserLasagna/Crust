# Tasks: Sentry Project Provisioning for Opt-In Error Tracking (`sentry-error-tracking`)

## 1. Tests (`crates/crust-app/tests/telemetry.rs`)
- [x] Split the local HTTP receiver into a raw-bytes reader shared by analytics and Sentry tests.
- [x] Add `opted_in_failure_reaches_sentry_with_release_and_operation_only` (local Sentry endpoint, envelope parsing, release/operation/environment, private-data scan).
- [x] Add `sentry_dsn_requires_exact_consent_and_a_valid_dsn` covering missing, `0`, `true`, ` 1`, empty and malformed DSNs.
- [x] Add `env_example_keeps_telemetry_off_and_the_dsn_empty`.

## 2. Secret Scanning and Documentation
- [x] Add the `sentry-dsn` rule to `.gitleaks.toml`; confirm it flags a real-format DSN and ignores test DSNs.
- [x] Add `docs/runbooks/sentry.md` (project settings, DSN handling, live test event, evidence).
- [x] Link the runbook from `PRIVACY.md`, `docs/observability.md`, and `docs/runbooks/operations.md`; note the DSN rule in `.env.example`.

## 3. Verification and Archive
- [x] Run `scripts/factory-intake sentry-error-tracking`, `scripts/in-container just gate`, and `scripts/openspec validate --all --strict --no-interactive`.
- [x] Archive `sentry-error-tracking` into the `telemetry` living spec via `scripts/openspec archive sentry-error-tracking --yes`.
