# Delta Specification: code-review

## MODIFIED Requirements

### Requirement: Bounded large-review validation
The automatic review workflow SHALL explicitly give the review validator a
100-turn budget through the pinned action's `review_validator_max_turns` input.
It MUST retain automatic code and security review, the deep review preset,
the 60-minute job deadline, and the existing reviewer trust boundary.
An exhausted budget MUST remain a visible failure, never an approval.

#### Scenario: A large review needs more than the default validator budget
- GIVEN a large pull request whose validation requires between 41 and 100 turns
- AND its review can complete within the 60-minute job deadline
- WHEN automatic review validates its candidate findings
- THEN the validator can continue up to 100 turns
- AND the review publishes its completed code and security results

#### Scenario: Validation still cannot complete
- GIVEN validation exhausts the explicit budget or the job deadline
- WHEN the review job fails
- THEN the contributor runs a **Claude Code** Standards and Spec review fallback
- AND failure or a clean skip is not treated as approval

### Requirement: Automated Pull Request Code Review
The repository SHALL run an automated code review on every non-draft pull request when it is opened, reopened, marked ready for review, or updated (`synchronize`), through a `pull_request` workflow that sets `automatic_review: true` and cancels superseded runs on push, and `cargo xtask check` MUST report a `workflows` finding when no such workflow exists.

#### Scenario: Review runs when a pull request is ready or updated
- GIVEN a non-draft pull request opened against `main` and `FACTORY_API_KEY` configured
- WHEN `.github/workflows/droid-review.yml` runs on `opened`, `ready_for_review`, `reopened`, or `synchronize`
- THEN `Factory-AI/droid-action` cancels any superseded run and reviews the latest head with `automatic_review: true`, posting its comments on the pull request

#### Scenario: Gate reports a missing reviewer
- GIVEN a workflow tree in which no `pull_request` workflow contains `automatic_review: true`
- WHEN `cargo xtask check` runs
- THEN it reports a `workflows` finding naming the missing automatic code review and exits `1`

## ADDED Requirements

### Requirement: Mandatory Droid or Claude Code Review Before Merge
Every pull request SHALL have a completed **Droid** (`Droid Auto Review` or `@droid review`) or **Claude Code** review on its final head commit before merge. A generic subagent alone, a skipped job, or a superseded/failed run MUST NOT satisfy this gate.

#### Scenario: Follow-up push keeps review current on final head
- GIVEN a PR whose earlier Droid review was superseded or invalidated by a newer push
- WHEN the new commit is pushed to the PR branch
- THEN `synchronize` triggers a fresh Droid Auto Review (or the contributor runs a Claude Code review on the final head) before merging

#### Scenario: Droid unavailable falls back to Claude Code
- GIVEN `Droid Auto Review` skips or fails solely due to quota, turn-budget exhaustion, validation deadline, or availability
- WHEN preparing the PR for merge
- THEN the contributor runs a read-only **Claude Code** review across Standards and Spec axes on the final diff, fixes valid findings, and posts the Claude Code review summary on the PR

## Cross-Spec Impact

The quality-gate capability continues to validate workflow trust rules. Factory handoff (`factory/stages/handoff.md`) now requires a completed Droid or Claude Code review on the final head before merge.

## Surface Parity

internal-only: CI review workflow and repository policy documentation change no Desktop GUI, WebAssembly, CLI, OpenAPI, or MCP application behavior.
