# Tasks: Project Board Auto-Add (`project-auto-add`)

## 1. Audit Command
- [x] Add `audit-project [--owner LOGIN] [--project N]` to `scripts/feature-pipeline` with the outcomes in `design.md`.
- [x] Add the `just audit-project` recipe.
- [x] Offline tests in `scripts/test-feature-pipeline`: all enabled, one disabled, one missing, API failure, invalid project number.

## 2. Runbook
- [x] Document the Project `#4` workflow settings, the test-issue check, and the audit in `docs/runbooks/operations.md`.

## 3. Verification and Archive
- [x] Run `scripts/factory-intake project-auto-add`, `scripts/test-feature-pipeline`, `scripts/in-container just gate`, and `scripts/openspec validate --all --strict --no-interactive`.
- [x] Archive `project-auto-add` into the `factory-pipeline` living spec via `scripts/openspec archive project-auto-add --yes`.

## 4. Maintainer Action (outside the repository)
- [ ] Apply the runbook settings in the Project `#4` UI, then confirm a test issue lands in `Todo` and `just audit-project` exits `0`.
