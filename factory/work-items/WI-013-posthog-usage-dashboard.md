# WI-013: PostHog Provisioning and Opt-in Usage Dashboard

- **Status**: `done`
- **GitHub Issue**: `#20` (`chore(telemetry): provision PostHog and an opt-in usage dashboard`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-16-posthog-usage-dashboard/`](../../openspec/changes/archive/2026-12-16-posthog-usage-dashboard/proposal.md); requirements synced into [`openspec/specs/product-analytics/spec.md`](../../openspec/specs/product-analytics/spec.md)
- **Area**: `crates/xtask/`, `crates/crust-app/src/flags.rs`, `scripts/`, `docs/`, `PRIVACY.md`
- **Target Branch**: `feat/issue-20-posthog-usage-dashboard`
- **Scorers**: `code-quality`: `approve` (`0.9`), `spec-conformance`: `approve` (`0.85`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake posthog-usage-dashboard
```

## Scope
Provision the PostHog project and an opt-in usage dashboard as reviewed code,
with client IP data discarded as `PRIVACY.md` describes, and give the
`Analytics` rollout (`CRUST_ANALYTICS_PERCENT`, expiry 2027-06-30) an owner and
a review date that the gate enforces.

## Acceptance Criteria
- [x] `scripts/factory-intake posthog-usage-dashboard` exits `0`.
- [x] `scripts/posthog-provision apply` creates or reuses the `Crust` project, sets and verifies `anonymize_ips`, and creates or updates the `Crust opt-in usage` dashboard (tool usage, save and open success rate); offline tests cover first run, rerun, refused IP setting, invalid settings and HTTP failure.
- [x] `crates/crust-app/src/flags.rs` gives `Analytics` owner `@LesserLasagna` and review `2027-03-31`; `cargo xtask check` reports a missing owner, missing or overdue review, and review after expiry.
- [x] `cargo xtask check` reports a dashboard event that `crust-app` does not emit.
- [x] Runbook, `PRIVACY.md` and `docs/observability.md` describe provisioning, rollout ownership and the review procedure.
- [x] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [x] OpenSpec change archived into the `product-analytics` living spec on handoff.
- [ ] Maintainer runs `scripts/posthog-provision apply` with a personal API key (requires credentials the pipeline does not hold; outside this work item's code).
