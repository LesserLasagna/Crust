# Proposal: Require Droid or Claude Code Review on Every PR Head

## Context
On PR #117 and PR #120, follow-up commits pushed while `Droid Auto Review` was running caused Droid to abort with `Review was superseded by a newer PR head or review; no findings were posted.`. Because `.github/workflows/droid-review.yml` lacked the `synchronize` trigger, Droid never re-ran on the final PR head. Additionally, `AGENTS.md`, `docs/code-review.md`, `factory/stages/handoff.md`, and `openspec/specs/code-review/spec.md` allowed falling back to any generic subagent instead of requiring **Droid** or **Claude Code**.

## Change
- Add `synchronize` to `.github/workflows/droid-review.yml` (`types: [opened, ready_for_review, reopened, synchronize]`) while retaining `concurrency.cancel-in-progress: true`, `persist-credentials: false`, `automatic_review: true`, `automatic_security_review: true`, and `review_validator_max_turns: '100'`.
- Update `openspec/specs/code-review/spec.md` with the `synchronize` trigger requirement and a mandatory `Droid` or `Claude Code` review requirement on every PR's final head commit before merge.
- Align `docs/code-review.md`, `AGENTS.md`, and `factory/stages/handoff.md` with the mandatory Droid-or-Claude-Code policy.

## Cross-Spec Impact
- `quality-gate`: continues enforcing `pull_request` workflow trust boundaries (`no pull_request_target`, `persist-credentials: false`, `automatic_review: true`).
- `factory-pipeline`: handoff gate (`gates.independent_review`) now requires a completed Droid or Claude Code review on the final PR head.

## Surface Parity
internal-only: CI review workflow and repository policy documentation change no Desktop GUI, WebAssembly, CLI, OpenAPI, or MCP application behavior.
