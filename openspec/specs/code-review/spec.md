# code-review Specification

## Purpose

Defines Crust's automated pull request code review, the trust boundary every review workflow keeps (no `pull_request_target`, no persisted checkout credentials beside pull-request code) as enforced by `cargo xtask check`, and the guide for reading and answering review comments.

## Requirements

### Requirement: Automated Pull Request Code Review
The repository SHALL run an automated code review on every non-draft pull request when it is opened, reopened, or marked ready for review, through a `pull_request` workflow that sets `automatic_review: true` and comments on the diff, and `cargo xtask check` MUST report a `workflows` finding when no such workflow exists.

#### Scenario: Review runs when a pull request is ready
- GIVEN a non-draft pull request opened against `main` and `FACTORY_API_KEY` configured
- WHEN `.github/workflows/droid-review.yml` runs
- THEN `Factory-AI/droid-action` reviews the diff with `automatic_review: true` and posts its comments on the pull request

#### Scenario: Gate reports a missing reviewer
- GIVEN a workflow tree in which no `pull_request` workflow contains `automatic_review: true`
- WHEN `cargo xtask check` runs
- THEN it reports a `workflows` finding naming the missing automatic code review and exits `1`

### Requirement: Reviewer Trust Boundary
No workflow SHALL trigger on `pull_request_target`, and every `actions/checkout` step in a job that can run on `pull_request` MUST set `persist-credentials: false`, so no reviewer runs pull-request code beside a persisted write token; `cargo xtask check` MUST report each violation with its file and line.

#### Scenario: Gate rejects a pull_request_target trigger
- GIVEN a workflow whose `on:` block lists `pull_request_target`
- WHEN `cargo xtask check` runs
- THEN it reports a `workflows` finding at the trigger line

#### Scenario: Gate rejects a persisted checkout token
- GIVEN a `pull_request` workflow with an `actions/checkout` step lacking `persist-credentials: false`
- WHEN `cargo xtask check` runs
- THEN it reports a `workflows` finding at the checkout line, while the same step in a workflow without a `pull_request` trigger, or in a job whose `if:` admits only other events, passes

### Requirement: Review Response Guide
`docs/code-review.md` SHALL describe each automated reviewer, when it runs or skips, how to read its comments, and how to respond to each comment, and `AGENTS.md` and `README.md` MUST link to it.

#### Scenario: Contributor finds the guide
- GIVEN a contributor reading `AGENTS.md` or `README.md`
- WHEN they follow the code review link
- THEN `docs/code-review.md` explains how to fix or answer every review comment and how to request a follow-up review with `@droid`
