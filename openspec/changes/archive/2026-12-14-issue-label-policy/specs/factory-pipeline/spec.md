# Delta Specification: Factory Pipeline — Issue Label Taxonomy Policy

## ADDED Requirements

### Requirement: Repository Issue Label Taxonomy Policy
Every issue in `LesserLasagna/Crust` SHALL carry exactly one `type:*` label (`type: feature`, `type: bug`, `type: chore`, `type: docs`, `type: incident`), at least one `area:*` label (`area: core`, `area: io`, `area: ui`, `area: ci`, `area: deps`, `area: telemetry`), and either one priority label (`P0`, `P1`, `P2`, `P3`) or `needs-triage`.

#### Scenario: Audit accepts compliant labeled issues
- GIVEN an issue carrying `type: feature`, `area: ui`, and either `P2` or `needs-triage`
- WHEN `scripts/feature-pipeline audit-labels <issue>` executes
- THEN the command exits `0` and reports the issue as compliant

#### Scenario: Audit rejects missing or duplicate taxonomy labels
- GIVEN an issue missing `type:*`, carrying duplicate `type:*` labels, missing `area:*`, or missing both `P0`-`P3` and `needs-triage`
- WHEN `scripts/feature-pipeline audit-labels` inspects that issue or `--all`
- THEN it prints the exact per-issue label violations to stderr and exits `1`

#### Scenario: CI workflow enforces label taxonomy on issue events
- GIVEN an issue opened, labeled, or unlabeled on GitHub
- WHEN `.github/workflows/feature-pipeline.yml` runs the `label-policy` job
- THEN `scripts/feature-pipeline audit-labels <issue>` validates the issue's taxonomy automatically
