# Tasks: Crash-Spike and Error-Rate Alerts (`sentry-alerts`)

## 1. Monitors and Alert as Code (`crates/xtask`)
- [x] Add `crates/xtask/src/alerts.rs` with `MONITORS`, `ALERT_NAME`, `Target::from_args`, `anchor`, `runbook_url`, `render_monitor`, `render_alert`, and the `alerts` runbook check from `design.md`.
- [x] Wire `cargo xtask sentry-alerts` and the `alerts` check into `crates/xtask/src/main.rs` and `crates/xtask/src/lib.rs`.
- [x] Unit tests: monitor content, exact rendered spike monitor and alert, crash hysteresis and custom target, escaping, anchors, every option error, and each runbook-check finding.

## 2. Apply Script
- [x] Add `scripts/sentry-alerts` (`plan`, `apply`) as designed.
- [x] Integration tests in `crates/xtask/tests/sentry_alerts.rs` with fake `cargo` and `curl`: update plus create with the alert connected, empty organization, token hidden, missing credentials, paginated lists, duplicate names, rejected write, non-array list, `plan`, unknown command.

## 3. Documentation
- [x] Add the `Sentry alerts` section with per-monitor response steps to `docs/runbooks/operations.md`.
- [x] Point `docs/observability.md` at the monitors and the apply script.

## 4. Verification and Archive
- [x] Run `scripts/factory-intake sentry-alerts`, `scripts/in-container just gate`, and `scripts/openspec validate --all --strict --no-interactive`.
- [x] Archive `sentry-alerts` into the `alerting` living spec via `scripts/openspec archive sentry-alerts --yes`.
