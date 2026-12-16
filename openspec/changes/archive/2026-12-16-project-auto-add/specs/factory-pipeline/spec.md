# Delta Specification: Factory Pipeline

## ADDED Requirements

### Requirement: Project Board Auto-Add Workflow Audit
`scripts/feature-pipeline audit-project` SHALL read the built-in workflows of the Crust project (default `LesserLasagna` Project `#4`) and exit `0` only when `Auto-add to project`, `Item added to project`, `Item closed`, and `Pull request merged` are all enabled; it MUST exit `1` naming each disabled or missing workflow, and exit `2` when the project cannot be read.

#### Scenario: All required workflows enabled
- GIVEN Project `#4` with `Auto-add to project`, `Item added to project`, `Item closed`, and `Pull request merged` enabled
- WHEN `scripts/feature-pipeline audit-project` runs
- THEN it queries the `LesserLasagna` project number `4`, prints `audit-project: OK`, and exits `0`

#### Scenario: Required workflow disabled or missing
- GIVEN Project `#4` where `Auto-add to project` is disabled or `Pull request merged` is absent
- WHEN `scripts/feature-pipeline audit-project` runs
- THEN it prints an `audit-project: FAIL` line naming each such workflow to stderr and exits `1`

#### Scenario: Project not readable
- GIVEN a token that cannot read Project `#4`, or a non-numeric `--project` value
- WHEN `scripts/feature-pipeline audit-project` runs
- THEN it exits `2` with an error naming the problem

### Requirement: Project Board Settings Runbook
`docs/runbooks/operations.md` SHALL document the Project `#4` settings that put every new issue and pull request on the board: auto-add filter `repo:LesserLasagna/Crust is:issue,pr`, `Item added to project` setting Status to `Todo`, `Item closed` and `Pull request merged` setting Status to `Done`, and a test-issue check for what the API cannot read.

#### Scenario: Maintainer applies and verifies the settings
- GIVEN a maintainer with admin access to Project `#4`
- WHEN they follow the runbook and open a test issue in `LesserLasagna/Crust`
- THEN the issue appears in the `Todo` column without manual action, `just audit-project` exits `0`, and closing the issue moves it to `Done`
