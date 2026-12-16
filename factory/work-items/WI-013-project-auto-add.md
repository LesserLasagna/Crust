# WI-013: Project Board Auto-Add

- **Status**: `done`
- **GitHub Issue**: `#24` (`chore(github): auto-add new issues and pull requests to the Crust project`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-16-project-auto-add/`](../../openspec/changes/archive/2026-12-16-project-auto-add/proposal.md); requirements synced into [`openspec/specs/factory-pipeline/spec.md`](../../openspec/specs/factory-pipeline/spec.md)
- **Area**: `scripts/`, `justfile`, `docs/runbooks/`
- **Target Branch**: `feat/issue-24-project-auto-add`
- **Scorers**: `code-quality`: `approve` (`0.9`), `spec-conformance`: `approve` (`0.9`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake project-auto-add
```

## Scope
Every new issue and pull request in `LesserLasagna/Crust` lands on Project
`#4` in `Todo` and moves to `Done` when closed or merged. The project settings
themselves can only be changed in the GitHub UI, so the repository ships the
runbook for them and an audit (`just audit-project`) that reports whether the
required built-in workflows are on.

## Acceptance Criteria
- [x] `scripts/factory-intake project-auto-add` exits `0`.
- [x] `scripts/feature-pipeline audit-project` exits `0` when the four required workflows are enabled, `1` naming each disabled or missing one, and `2` when the project cannot be read; offline tests cover each case.
- [x] `docs/runbooks/operations.md` documents the auto-add filter `repo:LesserLasagna/Crust is:issue,pr`, Status `Todo` on add, Status `Done` on close and merge, and the test-issue check.
- [x] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [x] OpenSpec change archived into the `factory-pipeline` living spec on handoff.
- [ ] Maintainer (outside the repository): settings applied in the Project `#4` UI and a test issue appears in `Todo` without manual action.
