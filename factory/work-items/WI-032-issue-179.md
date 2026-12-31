# WI-032: issue-179

- **Status**: `handoff`
- **GitHub Issue**: `#179`
- **OpenSpec Change**: `issue-179` (living spec: `openspec/specs/factory-pipeline/spec.md`)
- **Area**: `ci`
- **Target Branch**: `feat/issue-179-issue-179`

## Admission Prerequisite

```sh
scripts/factory-intake issue-179
```

## Scope

Documentation-only (`internal-only:`) factory operations update adding a concise **Cache volume hygiene and board audits** subsection under `## Prerequisites` in `docs/automation.md`.

## Acceptance Criteria

1. `docs/automation.md` includes `### Cache volume hygiene and board audits` under `## Prerequisites` documenting `scripts/factory-volumes list` and `scripts/factory-volumes cleanup` (referencing the `orphaned-volumes` offline readiness check), plus `scripts/feature-pipeline audit-project` and `scripts/feature-pipeline audit-labels --all --state all`, using exact repository paths that pass `cargo xtask check`.
2. OpenSpec change `issue-179` includes `## Surface Parity` (`internal-only:`) and `## Cross-Spec Impact`, avoids requirement title collisions across `openspec/specs/*/spec.md` and active changes, and passes `scripts/check-spec-first cross-specs` and `scripts/openspec validate --all --strict --no-interactive`.
3. `scripts/in-container just gate` prints `gate: PASSED, every step ran` without modifying `Cargo.toml`, `Cargo.lock`, `deny.toml`, or governance control files.
