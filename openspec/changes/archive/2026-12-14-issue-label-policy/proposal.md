# Proposal: Repository Issue Label Taxonomy Policy (`issue-label-policy`)

## Why

GitHub issue `#15` and the project backlog specification require every issue
in `LesserLasagna/Crust` to carry consistent taxonomy labels (`type:*`, `area:*`,
and `P0`–`P3` or `needs-triage`). Previously, backlog issues `#1`–`#8`, `#10`,
and `#15` missed required labels and nothing checked new or edited issues.

## What Changes

- **Living OpenSpec policy**: Add `Repository Issue Label Taxonomy Policy` to
  `openspec/specs/factory-pipeline/spec.md`.
- **CLI enforcement (`scripts/feature-pipeline`)**: Add `audit-labels`
  subcommand supporting single-issue (`audit-labels <issue>`) and repo-wide
  (`audit-labels --all [--state open|all]`) validation, plus `just audit-labels`
  in `justfile`.
- **Offline tests (`scripts/test-feature-pipeline`)**: Add deterministic tests
  for compliant issues, `needs-triage`, missing/duplicate `type:*`, missing
  `area:*`, missing/duplicate priority, and `--all` audits.
- **GitHub Actions (`.github/workflows/feature-pipeline.yml`)**: Run
  `scripts/feature-pipeline audit-labels` automatically on `issues` (`opened`,
  `labeled`, `unlabeled`) events.

## Out of Scope

- Automatically guessing or rewriting labels via LLM in CI (audit fails loudly
  instead so missing labels are corrected deliberately).
- Modifying `crust-core` or `crust-app` Rust code.
