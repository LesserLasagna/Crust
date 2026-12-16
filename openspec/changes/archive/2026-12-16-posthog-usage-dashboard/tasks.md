# Tasks: PostHog Provisioning and Opt-in Usage Dashboard (`posthog-usage-dashboard`)

## 1. Definitions as Code (`crates/xtask`)
- [x] Add `crates/xtask/src/posthog.rs` with the project, privacy setting, dashboard and three insight definitions, `render_plan`, and the `posthog` drift check.
- [x] Add `cargo xtask posthog` and wire the drift check into `cargo xtask check`.
- [x] Unit tests: well-formed JSON, escaping, every insight query, drift check with present, missing and absent events, command output.

## 2. Rollout Ownership (`crates/crust-app`, `crates/xtask`)
- [x] Add `owner` and `review` to `FlagSpec`; set `Analytics` to `@LesserLasagna`, review `2027-03-31`.
- [x] Extend the `flags` check with missing owner, missing review, overdue review and review-after-expiry findings, with unit tests for each.

## 3. Provisioning Script
- [x] Add `scripts/posthog-provision plan|apply` (idempotent by name, IP setting verified first, key only on curl stdin).
- [x] Add `scripts/test-posthog-provision` with a fake `curl`, and the `just test-posthog` recipe.

## 4. Documentation
- [x] Operations runbook: provisioning, rollout, owner and review procedure.
- [x] Update `PRIVACY.md` and `docs/observability.md`.

## 5. Verification and Archive
- [x] Run `scripts/factory-intake posthog-usage-dashboard`, `just test-posthog`, `scripts/in-container just gate`, and `scripts/openspec validate --all --strict --no-interactive`.
- [x] Archive `posthog-usage-dashboard` into the `product-analytics` living spec via `scripts/openspec archive posthog-usage-dashboard --yes`.
