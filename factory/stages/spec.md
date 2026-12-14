# Stage: Spec

Produce an OpenSpec change proposal under `openspec/changes/<change-name>/`
(plus any supplementary Rust API detail in `docs/specs/`) before implementation
begins.

## Requirements
- Author `proposal.md`, delta `specs/<capability>/spec.md`, `design.md`, and
  `tasks.md` following `openspec/config.yaml`.
- Use `### Requirement: <name>` (`SHALL`/`MUST`, <= 500 characters) and
  `#### Scenario: <name>` (`GIVEN`/`WHEN`/`THEN`) in every spec file.
- Define exact public types, error variants, edge cases, and test plans that
  maintain the >=90% line-coverage floor in `just gate`.
- Admission gate: must pass `scripts/factory-intake <change-name>` (which runs
  `openspec validate --strict`) before `implement` may begin.
