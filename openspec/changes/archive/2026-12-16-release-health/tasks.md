# Tasks: Release Health Dashboard and Release Notifications (`release-health`)

## 1. Telemetry (`crates/crust-app`)
- [x] Set the operation transaction status (`ok` / `internal_error`) in `src/telemetry.rs`.
- [x] Unit test: captured transactions carry the status for a successful and a failed operation.

## 2. Dashboard
- [x] Add `docs/dashboards/release-health.json` with the three widgets from `design.md`.
- [x] Add `scripts/sentry-dashboard` (create or update, prints the URL).

## 3. Release Notification
- [x] Add `scripts/release-notify` (tag validation, Sentry release and deploy markers, webhook message, notice when unconfigured).
- [ ] Add the `release-notify.yml` workflow (`release: published` notify job; `pull_request` test job). Written and linted, but pending the maintainer: the pipeline token cannot push workflow files, so the pull request carries it in its description.
- [x] Add `scripts/test-release-health` covering every edge case in `design.md` offline.

## 4. Documentation
- [x] Link the dashboard from `docs/observability.md`; document provisioning and notification settings.
- [x] Mention the notification in `docs/runbooks/operations.md`.
- [x] Note the transaction success status in `PRIVACY.md`.

## 5. Verification and Archive
- [x] Run `scripts/factory-intake release-health`, `scripts/test-release-health`, `scripts/in-container just gate`, and `scripts/openspec validate --all --strict --no-interactive`.
- [x] Archive `release-health` into the `release-observability` living spec via `scripts/openspec archive release-health --yes`.
