# code-review Specification

## Purpose

Defines Crust's automated pull request code review, the trust boundary every review workflow keeps (no `pull_request_target`, no persisted checkout credentials beside pull-request code) as enforced by `cargo xtask check`, and the guide for reading and answering review comments.

## Requirements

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
- THEN the contributor follows the documented independent Standards and Spec review fallback
- AND failure or a clean skip is not treated as approval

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

## Cross-Spec Impact

The quality-gate capability continues to validate workflow trust rules.
Factory handoff still requires completed independent review before merge.
This changes review capacity, not approval or merge requirements.

## Surface Parity

internal-only: CI review configuration changes no Desktop GUI, CLI, OpenAPI,
or MCP application behavior.
