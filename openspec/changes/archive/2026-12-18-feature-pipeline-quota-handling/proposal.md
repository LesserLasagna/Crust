# Proposal: Non-Fatal Quota Pause and Main Branch Signal Hygiene

## Why

GitHub Actions run `50183488614` (`main` @ `41d19ba`, triggered by an `issues` event on `#87`) failed because Factory Droid hit HTTP `402 Payment Required` (`5-hour standard usage limit ... Switch to Droid Core to continue`) and `scripts/run-droid-pipeline` exited `1`, triggering `Run failed: feature-pipeline - main` alerts even though `main` had no regression. Likewise, strict `label-policy` checks on `issues` events run on the default branch context and send spurious `main` failure emails when an unlabelled issue is opened.

## What Changes

- Update `scripts/run-droid-pipeline` to tee `droid` output, detect HTTP `402` / `429` quota and rate-limit errors, extract reset timing hints, pause the target issue at `stage:blocked`, emit `::warning::` + `$GITHUB_STEP_SUMMARY`, and exit `75` by default or `0` when `FACTORY_NONFATAL_QUOTA=1` (preserving `exit 1` for genuine non-quota failures).
- Update `.github/workflows/feature-pipeline.yml` to set `FACTORY_NONFATAL_QUOTA: "1"` on `droid-pipeline` and report `issues`-event `label-policy` violations as `::warning::` + `$GITHUB_STEP_SUMMARY` (while keeping `scripts/feature-pipeline audit-labels` strictly `exit 1` for CLI/local callers).
- Extend `scripts/test-feature-pipeline` with deterministic offline stubbed-`droid` tests covering HTTP `402`, HTTP `429`, non-quota crash (`exit 1`), and success runs.

## Cross-Spec Impact

- `factory-pipeline`: adds `Requirement: Non-Fatal Quota Pause and Main Branch Signal Hygiene`.
- All other specs (`paint-ui`, `canvas-core`, `png-io`, `crust-api`, `crust-cli`, `crust-mcp`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `quality-gate`, `release-observability`): unchanged.

## Surface Parity

- `internal-only:` CI workflow automation (`feature-pipeline.yml`), board runner (`scripts/run-droid-pipeline`), and offline test suite (`scripts/test-feature-pipeline`); exposes no runtime GUI (`crust-app`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`) behavior.
