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
- THEN the contributor runs a **Claude Code** Standards and Spec review fallback
- AND failure or a clean skip is not treated as approval

### Requirement: Automated Pull Request Code Review
The repository SHALL run automated review on every non-draft PR when `opened`, `reopened`, `ready_for_review`, or `synchronize`, through a `pull_request` workflow setting `automatic_review: true` and cancelling superseded runs on push. `cargo xtask check` MUST validate activity types (block and inline flow mappings), `concurrency.group` property boundaries, and reviewer `if:` precedence via structured grammar checks, reporting a `workflows` finding when none qualifies.

#### Scenario: Review runs when a pull request is ready or updated
- GIVEN a non-draft pull request opened against `main` and `FACTORY_API_KEY` configured
- WHEN `.github/workflows/droid-review.yml` runs on `opened`, `ready_for_review`, `reopened`, or `synchronize`
- THEN `Factory-AI/droid-action` cancels any superseded run and reviews the latest head with `automatic_review: true`, posting its comments on the pull request

#### Scenario: Gate reports a missing reviewer
- GIVEN a workflow tree in which no `pull_request` workflow contains `automatic_review: true`
- WHEN `cargo xtask check` runs
- THEN it reports a `workflows` finding naming the missing automatic code review and exits `1`

#### Scenario: Structured grammar validates reviewer guards, concurrency groups, and inline mappings
- GIVEN a `pull_request` review workflow using parenthesized `if:` guards (e.g. `(github.event_name == 'pull_request' || github.event_name == 'issues') && github.event.action != 'synchronize'`), `concurrency.group` referencing `github.ref_type`/`github.ref_protected` instead of exact `github.ref`, or inline `pull_request:` flow mappings with sibling or reordered keys (e.g. `{branches: ['**'], types: [...]}`)
- WHEN `cargo xtask check` evaluates the workflow
- THEN parenthesized `synchronize` exclusions and non-`github.ref` prefix properties disqualify the reviewer, while valid sibling/reordered inline flow mappings and exact `github.ref` / `github.event.pull_request.number` concurrency groups qualify

### Requirement: Mandatory Droid or Claude Code Review Before Merge
Every pull request SHALL have a completed **Droid** (`Droid Auto Review` or `@droid review`) or **Claude Code** review (automated CI fallback or manual `claude` CLI review) on its final head commit before merge. A generic subagent alone, a skipped job, or a superseded/failed run MUST NOT satisfy this gate.

#### Scenario: Follow-up push keeps review current on final head
- GIVEN a PR whose earlier Droid review was superseded or invalidated by a newer push
- WHEN the new commit is pushed to the PR branch
- THEN `synchronize` triggers a fresh Droid Auto Review (or automated/manual Claude Code review on the final head) before merging

#### Scenario: Droid unavailable falls back to Claude Code
- GIVEN `Droid Auto Review` skips or fails solely due to quota, turn-budget exhaustion, validation deadline, or availability
- WHEN preparing the PR for merge
- THEN either the automated CI fallback (`ANTHROPIC_API_KEY`) or the contributor runs a read-only **Claude Code** review across Standards and Spec axes on the final diff, fixes valid findings, and posts the Claude Code review summary on the PR

### Requirement: Reviewer Trust Boundary
No workflow SHALL trigger on `pull_request_target`, and every `actions/checkout` step in a job that can run on `pull_request` MUST set `persist-credentials: false`, so no reviewer runs pull-request code beside a persisted write token; `cargo xtask check` MUST evaluate trigger lists and `if:` guards with structured grammar checks (parenthesized precedence and exact event-name literals) and report each violation with its file and line.

#### Scenario: Gate rejects a pull_request_target trigger
- GIVEN a workflow whose `on:` block lists `pull_request_target`
- WHEN `cargo xtask check` runs
- THEN it reports a `workflows` finding at the trigger line

#### Scenario: Gate rejects a persisted checkout token
- GIVEN a `pull_request` workflow with an `actions/checkout` step lacking `persist-credentials: false`
- WHEN `cargo xtask check` runs
- THEN it reports a `workflows` finding at the checkout line, while the same step in a workflow without a `pull_request` trigger, or in a job whose `if:` admits only other events (such as exact `github.event_name == 'pull_request_review'`), passes

### Requirement: Review Response Guide
`docs/code-review.md` SHALL describe each automated reviewer, when it runs or skips, how to read its comments, and how to respond to each comment, and `AGENTS.md` and `README.md` MUST link to it.

#### Scenario: Contributor finds the guide
- GIVEN a contributor reading `AGENTS.md` or `README.md`
- WHEN they follow the code review link
- THEN `docs/code-review.md` explains how to fix or answer every review comment and how to request a follow-up review with `@droid`

### Requirement: Factory-AI/droid-action Pin Parity
Every `Factory-AI/droid-action` reference under `.github/workflows/` (both `uses:` actions and `actions/checkout` `repository:` checkouts) SHALL pin an explicit 40-character commit SHA, and all workflows MUST share the same SHA. `cargo xtask check` MUST report a `workflows` finding for any non-SHA ref or mismatched SHA.

#### Scenario: Matching pinned SHAs pass workflow checks
- GIVEN workflows referencing `Factory-AI/droid-action` via `uses:` and `actions/checkout` `repository:` with the same 40-character SHA
- WHEN `cargo xtask check` runs
- THEN it reports no `workflows` pin finding

#### Scenario: Drifted or floating refs fail workflow checks
- GIVEN a workflow using a tag ref (such as `@v15`) or a different 40-character SHA than another workflow
- WHEN `cargo xtask check` runs
- THEN it reports a `workflows` finding at the offending step line naming the problem

### Requirement: Automated Claude Code Review Fallback
When `Droid Auto Review` skips or fails (quota exhaustion, missing `FACTORY_API_KEY`, or failed `Setup Bun`) in `.github/workflows/droid-review.yml`, and `ANTHROPIC_API_KEY` is configured, the workflow SHALL run the trusted base `scripts/claude-review` fallback across Standards and Spec axes and post its PR summary. If `ANTHROPIC_API_KEY` is absent or the fallback fails, the job MUST emit a notice and fail whenever `FACTORY_API_KEY` was set and neither reviewer succeeded.

#### Scenario: Droid hits usage limit and Anthropic key is configured
- GIVEN a non-draft pull request where `Run Droid Auto Review` fails (for example due to `usage_limit`)
- AND `ANTHROPIC_API_KEY` is configured as a repository secret
- WHEN `.github/workflows/droid-review.yml` executes the fallback step
- THEN `scripts/claude-review` runs a read-only Standards and Spec review against the PR diff and posts the summary comment on the PR
- AND the `droid-review` job completes green only after the fallback review succeeds

#### Scenario: Bun setup fails and Anthropic key is configured
- GIVEN a non-draft pull request with both `FACTORY_API_KEY` and `ANTHROPIC_API_KEY` configured where `Setup Bun` fails (for example during an upstream Bun download or checksum verification failure)
- WHEN `.github/workflows/droid-review.yml` continues after the failure-tolerant `Setup Bun` step
- THEN `Checkout pinned review action`, `Bind retargeted reviews to fresh code and security results`, and `Run Droid Auto Review` are skipped
- AND `Run Claude Code Review Fallback` invokes the trusted base `scripts/claude-review` helper with `reason=bun_setup_failed` and supported CLI flags
- AND the `droid-review` job completes green only after the fallback review succeeds

#### Scenario: Neither reviewer succeeds with Factory key configured
- GIVEN a non-draft pull request with `FACTORY_API_KEY` configured where `Setup Bun` or `Run Droid Auto Review` fails
- AND either `ANTHROPIC_API_KEY` is absent or `Run Claude Code Review Fallback` exits nonzero (while the workflow is not cancelled)
- WHEN `.github/workflows/droid-review.yml` evaluates the final `!cancelled()` fail-closed step
- THEN it emits a clear `::notice::` that neither reviewer succeeded
- AND the `droid-review` job fails rather than reporting a false approval

### Requirement: Optional Claude Opus Lean Review in Review Stage
In `In Review` with an open PR and local `claude`, `scripts/pr-lean-review` SHALL run Claude Opus without repo hooks, MCP, or built-in tools (`--tools ""`, `--strict-mcp-config`, `--setting-sources user`, empty cwd, tokens stripped) on the exact PR diff and post `<!-- crust-lean-review:v1 head=<sha> base=<base> status=<clean|findings> -->` with zero AI attribution. Missing `claude` exits `0` (`2` with `--require-claude`). Matching `(head, base)` skips unless `--force`.

#### Scenario: Claude CLI available posts marked comment once per comparison
- GIVEN an open PR at base `base123` and head `abc123` with no existing trusted `crust-lean-review:v1` comment for `(abc123, base123)` and `claude` available
- WHEN `scripts/pr-lean-review <pr>` runs
- THEN `claude` runs read-only (`--model opus --permission-mode plan --tools "" --strict-mcp-config --setting-sources user`) in an empty temp directory with `GH_TOKEN`, `GITHUB_TOKEN`, `PIPELINE_GH_TOKEN`, and `FACTORY_API_KEY` removed
- AND the PR receives a `<!-- crust-lean-review:v1 head=abc123 base=base123 status=<clean|findings> -->` comment with zero AI attribution
- AND re-running on `(abc123, base123)` without `--force` exits `0` without spawning `claude` again, while a legacy base-less marker does not suppress a new run

#### Scenario: Claude CLI unavailable skips gracefully
- GIVEN `claude` CLI is not available on `PATH`
- WHEN `scripts/pr-lean-review <pr>` runs without `--require-claude`
- THEN it prints a skip notice and exits `0`, whereas passing `--require-claude` exits `2`

### Requirement: Mechanical PR Review Comment Check
`scripts/check-pr-comments` SHALL validate GraphQL `reviewThreads` (`hasNextPage: false`), check `reviewDecision`, and verify trusted header markers, failing closed on full 100-item REST pages. Lean-review `findings` on any base block until a later exact `(head, base)` `clean` or head-scoped `crust-review-addressed:v1`; `--require-lean-review` requires an exact `(head, base)` review. Exits `0` only with zero blockers (else `1`); `delivery.py` enforces the same guard.

#### Scenario: Clean PR with resolved threads and addressed comments passes
- GIVEN an open PR with all `reviewThreads` resolved, no `CHANGES_REQUESTED`, and either no current-head findings or a later `status=clean` / `<!-- crust-review-addressed:v1 head=<sha> -->` comment
- WHEN `scripts/check-pr-comments <pr>` runs
- THEN it exits `0` and reports the PR clear of unaddressed review feedback

#### Scenario: Unresolved thread or unaddressed lean-review findings fail closed
- GIVEN an open PR with an unresolved review thread, `CHANGES_REQUESTED`, or a current-head `crust-lean-review:v1` comment with `status=findings` and no later addressed marker
- WHEN `scripts/check-pr-comments <pr>` runs (or `delivery.py` evaluates `Delivery.checks`)
- THEN `scripts/check-pr-comments` lists every blocker and exits `1`, and `delivery.py` refuses merge

### Requirement: Bounded Lean Review Revision Loop
On `implementation` factory-delivery PRs, trusted unaddressed `crust-lean-review:v1` `status=findings` comments SHALL be routed as bounded untrusted review data through the shared revision budget (`attempts.revision`) alongside `droid-review`, while metadata/non-implementation PRs and the final pre-merge TOCTOU guard MUST continue to fail closed without auto-revision.

#### Scenario: Implementation PR routes lean-review findings through bounded revision
- GIVEN an open `implementation` factory-delivery PR with a trusted unaddressed `crust-lean-review:v1` `status=findings` comment on `(head, base)` and remaining revision budget
- WHEN `Delivery.evaluate_review_state` runs
- THEN it returns `("revise", ReviewRevisionNeeded(..., source="lean-review"))` with bounded sanitized findings framed as untrusted data and consumes the shared `attempts.revision` budget

#### Scenario: Metadata PR and final pre-merge TOCTOU guard still fail closed
- GIVEN a `metadata` delivery PR or a late `crust-lean-review:v1` `status=findings` comment appearing right before merge in `Delivery.merge`
- WHEN review evaluation or final pre-merge verification runs
- THEN `delivery.py` raises `ValueError` without launching auto-revision or persisting `verified`

## Cross-Spec Impact

The quality-gate capability continues to validate workflow trust rules.
Factory handoff still requires completed independent review before merge.
This changes review capacity, not approval or merge requirements.

## Surface Parity

internal-only: CI review configuration changes no Desktop GUI, CLI, OpenAPI,
or MCP application behavior.
