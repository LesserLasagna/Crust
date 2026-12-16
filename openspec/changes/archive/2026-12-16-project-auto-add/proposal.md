# Proposal: Project Board Auto-Add (`project-auto-add`)

## Why

GitHub issue `#24`: issues and pull requests appear on the
[Crust project](https://github.com/users/LesserLasagna/projects/4) (Project
`#4`) only when someone adds them. `scripts/feature-pipeline` adds items it
touches when `FACTORY_PROJECT_NUMBER` is set, but anything else an agent opens
stays off the board. GitHub's built-in project workflows fix this, yet they can
only be switched on in the project settings UI, and nothing in the repository
says which ones Crust relies on or lets anyone check that they are on.

## What Changes

- **Audit command (`scripts/feature-pipeline audit-project`)**: reads Project
  `#4` built-in workflows through the GitHub GraphQL API and exits `1` unless
  `Auto-add to project`, `Item added to project`, `Item closed`, and
  `Pull request merged` are all enabled. Exits `2` when the project cannot be
  read (for example, a token without the `read:project` scope).
- **Recipe (`justfile`)**: `just audit-project` runs the audit.
- **Runbook (`docs/runbooks/operations.md`)**: the exact project settings to
  apply (auto-add filter `repo:LesserLasagna/Crust is:issue,pr`, new items set
  to `Todo`, closed items and merged pull requests set to `Done`), how to
  verify them with a test issue, and what the API cannot verify.
- **Tests (`scripts/test-feature-pipeline`)**: offline cases for every audit
  outcome using the stubbed `gh`.

## Affected Crates

- None. `crust-core`, `crust-app`, and `xtask` are unchanged.
- No new dependencies; no `deny.toml` license impact.

## Out of Scope

- Switching the workflows on. GitHub exposes no API to enable a built-in
  project workflow or edit its filter; the maintainer applies the settings in
  the project UI by following the runbook.
- A custom Actions workflow that adds items to the project (it would need a
  personal token secret and duplicate the built-in workflow the issue asks for).
- Running the audit in CI: the Actions `GITHUB_TOKEN` cannot read a user-owned
  project.
- Any change to the paint feature set.
