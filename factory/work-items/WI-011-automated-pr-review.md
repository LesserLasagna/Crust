# WI-011: Automated Code Review on Pull Requests

- **Status**: `implement`
- **GitHub Issue**: `#13` (`chore(ci): add automated code review on pull requests`)
- **OpenSpec Change**: [`openspec/changes/automated-pr-review/`](../../openspec/changes/automated-pr-review/proposal.md)
- **Area**: `.github/workflows/`, `crates/xtask/`, `docs/`, `AGENTS.md`
- **Target Branch**: `feat/issue-13-automated-pr-review`

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake automated-pr-review
```

## Scope
Every pull request gets an automated review that comments on the diff
(`.github/workflows/droid-review.yml`), the reviewer never runs pull-request
code with a write token, the gate enforces that trust boundary mechanically
(`cargo xtask check`), and `docs/code-review.md` explains how to read and
answer review comments.

## Acceptance Criteria
- [x] `scripts/factory-intake automated-pr-review` exits `0`.
- [x] `cargo xtask check` reports a `workflows` finding for a `pull_request_target` trigger, for a checkout in a pull-request workflow without `persist-credentials: false`, and when no pull-request workflow runs an automatic review; unit tests cover each case and a clean tree.
- [x] `.github/workflows/droid-review.yml` documents its trust boundary and passes the new check.
- [x] `docs/code-review.md` explains each automated reviewer, how to read its comments, and how to respond; `AGENTS.md` and `README.md` link to it.
- [x] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [ ] OpenSpec change archived into the `code-review` living spec on handoff.
