# WI-013: Sentry Project Provisioning for Opt-In Error Tracking

- **Status**: `done`
- **GitHub Issue**: `#16` (`chore(telemetry): provision the Sentry project for opt-in error tracking`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-16-sentry-error-tracking/`](../../openspec/changes/archive/2026-12-16-sentry-error-tracking/proposal.md); requirements synced into [`openspec/specs/telemetry/spec.md`](../../openspec/specs/telemetry/spec.md)
- **Area**: `crates/crust-app/tests/`, `.gitleaks.toml`, `docs/`, `PRIVACY.md`, `.env.example`
- **Target Branch**: `feat/issue-16-sentry-error-tracking`
- **Scorers**: `code-quality`: `approve` (`1.0`), `spec-conformance`: `approve` (`0.9`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake sentry-error-tracking
```

## Scope
Sentry is wired into `crust-app` (`#11`), but no project or DSN exists. This
work item makes provisioning repeatable and verifiable from the repository:
a runbook with the exact project privacy settings (data scrubbing on, IP
storage off), DSN handling that keeps the key out of git and out of builds
that did not opt in, a gitleaks rule that rejects committed DSNs, and an
end-to-end test proving that one opted-in failure event carries release and
operation and no paths or document data. Creating the project in the Sentry
organization and sending the live test event need Sentry account access and
are operator steps described in `docs/runbooks/sentry.md`.

## Acceptance Criteria
- [x] `scripts/factory-intake sentry-error-tracking` exits `0`.
- [x] `docs/runbooks/sentry.md` lists the project settings (data scrubbing and default scrubbers on, IP storage off, restricted access, retention), DSN distribution, and the live test-event procedure; `PRIVACY.md`, `docs/observability.md`, and `docs/runbooks/operations.md` link to it.
- [x] A Sentry DSN with an ingest host fails `gitleaks`; `.env.example` keeps `CRUST_TELEMETRY=0` and an empty `CRUST_SENTRY_DSN`, checked by a test.
- [x] A test sends one failure through `Telemetry::record` to a local Sentry endpoint and asserts release `crust@<version>`, tag `operation`, environment `desktop`, and no paths, user, or host data in any envelope.
- [x] A DSN without `CRUST_TELEMETRY=1`, or an invalid DSN, builds no Sentry client (test).
- [x] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [x] OpenSpec change archived into a `telemetry` living spec on handoff.
- [ ] Pending, outside this repository: an operator must create the project with the runbook settings, store the DSN, send the test event, and record the evidence on `#16`.
