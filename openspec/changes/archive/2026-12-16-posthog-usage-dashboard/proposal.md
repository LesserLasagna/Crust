# Proposal: PostHog Provisioning and Opt-in Usage Dashboard (`posthog-usage-dashboard`)

## Why

GitHub issue `#20`: `crust-app` sends allowlisted `save`, `open` and `tool`
events to PostHog for consenting sessions (`#11`), but no PostHog project,
dashboard, or rollout owner exists, and `CRUST_ANALYTICS_PERCENT` stays at 0.
Provisioning by hand in a web UI is unreviewable and drifts from `PRIVACY.md`.

## What Changes

- **Provisioning as code (`crates/xtask`, `scripts/`)**: `cargo xtask posthog`
  renders the project, privacy setting, dashboard and insight bodies;
  `scripts/posthog-provision plan|apply` prints them or applies them to
  PostHog idempotently. `apply` creates or reuses the `Crust` project, turns
  on "Discard client IP data" (`anonymize_ips`) and verifies it, and creates or
  updates the `Crust opt-in usage` dashboard with tool usage and save/open
  success-rate insights.
- **Rollout ownership (`crates/crust-app`, `crates/xtask`)**: every flag in
  `crates/crust-app/src/flags.rs` names an `owner` and a `review` date. The
  `Analytics` flag (`CRUST_ANALYTICS_PERCENT`, expiry 2027-06-30) is owned by
  `@LesserLasagna` with review on 2027-03-31. `cargo xtask check` reports a
  missing owner, a missing or overdue review date, and a review after expiry.
- **Drift check**: `cargo xtask check` reports a dashboard event that
  `crust-app` does not emit.
- **Offline tests**: `scripts/test-posthog-provision` (`just test-posthog`)
  runs `apply` against a fake `curl`.
- **Documentation**: operations runbook section for provisioning, rollout and
  review; `PRIVACY.md` and `docs/observability.md` updated.

## Affected Crates

- `crust-app`: two metadata fields on `FlagSpec`; no runtime behavior change.
- `xtask`: new `posthog` module and subcommand, extended `flags` check.
- No new dependencies; no `deny.toml` license impact.

## Out of Scope

- Running `apply` against the live PostHog organization: it needs a personal
  API key the repository does not hold. The maintainer runs it once.
- Running `just test-posthog` in the gate workflow: changing
  `.github/workflows/` needs a token with `workflows` permission, so the
  maintainer adds that step.
- Raising `CRUST_ANALYTICS_PERCENT` above 0; that is the owner's rollout
  decision recorded in the runbook.
- New event properties (for example, which tool was chosen); the allowlist in
  `PRIVACY.md` stays unchanged.
- Any change to the paint feature set or `crust-core`.
