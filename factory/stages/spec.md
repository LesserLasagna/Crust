# Stage: Spec

Produce an OpenSpec change proposal under `openspec/changes/<change-name>/`
before implementation begins. Keep any supplementary Rust API detail inside that
change directory; `docs/specs/` is read-only context for this stage.

## Requirements
- Author `proposal.md`, delta `specs/<capability>/spec.md`, `design.md`, and
  `tasks.md` following `openspec/config.yaml`.
- Include `.openspec.yaml` and the assigned work-item with exact issue/branch
  identity and nonterminal `spec` status.
- Use `### Requirement: <name>` (`SHALL`/`MUST`, <= 500 characters) and
  `#### Scenario: <name>` (`GIVEN`/`WHEN`/`THEN`) in every spec file.
- Define exact public types, error variants, edge cases, and test plans that
  maintain the >=90% line-coverage floor in `just gate`.
- Admission gate: must pass `scripts/factory-intake <change-name>` (which runs
  `openspec validate --strict`) before `implement` may begin.

Return the exact artifact list and assigned identity in `<checkout>/.factory/result.json`.
The controller runs admission after adoption; the worker does not advance labels.
