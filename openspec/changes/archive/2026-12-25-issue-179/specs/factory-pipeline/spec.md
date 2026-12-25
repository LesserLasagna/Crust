# Delta Specification: Factory Pipeline

## ADDED Requirements

### Requirement: Factory Operations Cache Hygiene and Board Audit Documentation
`docs/automation.md` SHALL include a `Cache volume hygiene and board audits` subsection under `## Prerequisites` documenting `scripts/factory-volumes list` and `scripts/factory-volumes cleanup` (referencing the `orphaned-volumes` offline readiness check), along with `scripts/feature-pipeline audit-project` and `scripts/feature-pipeline audit-labels --all --state all`, using exact repository paths that pass `cargo xtask check`.

#### Scenario: Operator locates cache volume hygiene commands under Prerequisites
- GIVEN a maintainer reading `## Prerequisites` in `docs/automation.md` after an `orphaned-volumes` offline readiness finding
- WHEN they inspect the `Cache volume hygiene and board audits` subsection
- THEN it documents `scripts/factory-volumes list` and `scripts/factory-volumes cleanup` and references the `orphaned-volumes` offline readiness check using exact existing repository paths

#### Scenario: Operator locates Project #4 and label taxonomy audit commands
- GIVEN a maintainer verifying Project #4 built-in workflows and repository issue label taxonomy from `docs/automation.md`
- WHEN they inspect the `Cache volume hygiene and board audits` subsection under `## Prerequisites`
- THEN it documents `scripts/feature-pipeline audit-project` and `scripts/feature-pipeline audit-labels --all --state all`

#### Scenario: Documentation and repository quality checks pass
- GIVEN the updated `docs/automation.md` file
- WHEN `cargo xtask check`, `typos`, `editorconfig-checker`, and `scripts/in-container just gate` run
- THEN every referenced repository path, relative link, and command passes with zero findings and the full gate prints `gate: PASSED, every step ran`
