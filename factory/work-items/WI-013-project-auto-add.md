# WI-013: Project Board Auto-Add

- **Status**: `implement`
- **GitHub Issue**: `#24` (`chore(github): auto-add new issues and pull requests to the Crust project`)
- **OpenSpec Change**: [`openspec/changes/project-auto-add/`](../../openspec/changes/project-auto-add/proposal.md)
- **Area**: `scripts/`, `justfile`, `docs/runbooks/`
- **Target Branch**: `feat/issue-24-project-auto-add`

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
- [ ] `scripts/factory-intake project-auto-add` exits `0`.
- [ ] `scripts/feature-pipeline audit-project` exits `0` when the four required workflows are enabled, `1` naming each disabled or missing one, and `2` when the project cannot be read; offline tests cover each case.
- [ ] `docs/runbooks/operations.md` documents the auto-add filter `repo:LesserLasagna/Crust is:issue,pr`, Status `Todo` on add, Status `Done` on close and merge, and the test-issue check.
- [ ] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [ ] OpenSpec change archived into the `factory-pipeline` living spec on handoff.
- [ ] Maintainer (outside the repository): settings applied in the Project `#4` UI and a test issue appears in `Todo` without manual action.
