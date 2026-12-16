# Proposal: Automated Code Review on Pull Requests (`automated-pr-review`)

## Why

GitHub issue `#13`: pull requests get a deterministic risk checklist
(`.github/workflows/pr-review.yml`, added in `#11`), and a Droid review
workflow (`.github/workflows/droid-review.yml`) exists, but nothing in the
gate keeps the reviewer's trust boundary intact, and no document tells a
contributor how to read and answer review comments. A later edit could switch
a workflow to `pull_request_target` or persist a write token next to
pull-request code without any check failing.

## What Changes

- **Gate check (`crates/xtask`)**: add a std-only `workflows` check to
  `cargo xtask check` that reports a finding when any workflow triggers on
  `pull_request_target`, when a workflow triggered by `pull_request` checks
  out code without `persist-credentials: false`, or when no
  `pull_request` workflow runs an automatic code review
  (`automatic_review: true`).
- **Workflow (`.github/workflows/droid-review.yml`)**: unchanged; it already
  passes the new check. `docs/code-review.md` explains why it uses
  `pull_request` and what a fork, Dependabot, or draft pull request gets.
- **Documentation**: add `docs/code-review.md` (reviewers, reading comments,
  responding, skipped reviews) and link it from `AGENTS.md` and `README.md`.

## Affected Crates

- `xtask` only. `crust-core` and `crust-app` are unchanged.
- No new dependencies; no `deny.toml` license impact.

## Out of Scope

- Changing the paint feature set, `crust-core`, or `crust-app`.
- Making the review a required status check (a branch-protection setting the
  maintainer owns).
- Reviewing every push (`synchronize`); the reviewer runs when a pull request
  is opened, reopened, or marked ready, and `@droid` requests a re-review.
- A full YAML parser; the check reads the workflow subset this repository uses.
