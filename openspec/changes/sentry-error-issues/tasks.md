# Tasks: Sentry Errors Become GitHub Issues (`sentry-error-issues`)

## 1. Sync Script
- [ ] Add `scripts/sentry-issues`: configuration validation, paginated Sentry group listing, allow-listed field reduction, marker lookup, latest-event link, create, update and reopen, `--dry-run`, summary line.
- [ ] Add `scripts/test-sentry-issues` with stubbed `curl` and `gh` covering every edge case in `design.md` (configuration errors, new group, privacy, duplicates, unchanged, reopen, pagination, malformed fields, failures, dry run).
- [ ] Add the `just test-sentry-issues` recipe.

## 2. Workflow
- [ ] Add `.github/workflows/sentry-issues.yml` (hourly and dispatch `sync` with configuration probe and serialized concurrency; path-filtered `test` on push and pull request; `persist-credentials: false`).

## 3. Documentation
- [ ] Document the pipeline, its configuration and privacy in `docs/observability.md`, `docs/runbooks/operations.md` and `PRIVACY.md`.

## 4. Verification and Archive
- [ ] Run `scripts/test-sentry-issues`, `scripts/factory-intake sentry-error-issues`, `scripts/in-container just gate`, and `scripts/openspec validate --all --strict --no-interactive`.
- [ ] Archive `sentry-error-issues` into the `error-insight` living spec via `scripts/openspec archive sentry-error-issues --yes`.
