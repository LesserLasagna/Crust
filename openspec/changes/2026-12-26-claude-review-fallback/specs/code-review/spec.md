# code-review Delta Specification

## ADDED Requirements

### Requirement: Automated Claude Code Review Fallback
When `Droid Auto Review` skips or fails (such as `usage_limit` quota exhaustion or missing `FACTORY_API_KEY`) in `.github/workflows/droid-review.yml`, and `ANTHROPIC_API_KEY` is configured, the workflow SHALL run a read-only **Claude Code** review across Standards and Spec axes on the PR diff and post the summary comment on the PR. If `ANTHROPIC_API_KEY` is absent, it MUST emit a notice and fail whenever Droid failed.

#### Scenario: Droid hits usage limit and Anthropic key is configured
- GIVEN a non-draft pull request where `Run Droid Auto Review` fails (for example due to `usage_limit`)
- AND `ANTHROPIC_API_KEY` is configured as a repository secret
- WHEN `.github/workflows/droid-review.yml` executes the fallback step
- THEN `scripts/claude-review` runs a read-only Standards and Spec review against the PR diff and posts the summary comment on the PR
- AND the `droid-review` job completes green only after the fallback review succeeds

#### Scenario: Droid fails and Anthropic key is absent
- GIVEN a non-draft pull request where `Run Droid Auto Review` fails
- AND `ANTHROPIC_API_KEY` is not configured
- WHEN `.github/workflows/droid-review.yml` evaluates the fallback condition
- THEN it emits a clear `::notice::` that Claude Code fallback was skipped due to missing `ANTHROPIC_API_KEY`
- AND the `droid-review` job fails rather than reporting a false approval

## MODIFIED Requirements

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

## Cross-Spec Impact

- `quality-gate`: `cargo xtask check` continues enforcing `pull_request` trigger, `persist-credentials: false`, `automatic_review: true`, and `Factory-AI/droid-action` pin parity.

## Surface Parity

internal-only: GitHub Actions CI review workflow and helper script (`droid-review.yml`, `scripts/claude-review`, `docs/code-review.md`).
