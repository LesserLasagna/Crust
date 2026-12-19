# Design: Require Droid or Claude Code Review on Every PR Head

## Decisions
1. **Trigger on `synchronize`**: `.github/workflows/droid-review.yml` already sets `concurrency.cancel-in-progress: true` scoped to workflow and PR number. Adding `synchronize` cancels stale review runs when new commits arrive and launches a fresh review on the final head without changing any trust boundary.
2. **Explicit reviewer set**: Every PR requires a completed review from either **Droid** (`Droid Auto Review` / `@droid review`) or **Claude Code** (`claude` CLI / Claude Code review) on its final head commit. A skipped, failed, superseded run or a generic subagent alone does not satisfy the merge gate.
3. **Fallback path**: When Droid skips or fails solely due to quota, turn-budget exhaustion, validation deadline, or availability (verified from the run log), the contributor runs a read-only Claude Code review across Standards (`AGENTS.md`, `docs/code-review.md`) and Spec (issue, OpenSpec, work item) axes, fixes valid findings, passes `just gate` and CI, and posts a concise review summary comment on the PR.
4. **No secret/token changes**: All existing `pull_request` trust boundaries remain untouched (`persist-credentials: false`, no `pull_request_target`, read-only token on forks/Dependabot).

## Cross-Spec Impact
- `quality-gate`: unchanged trust rules validated by `cargo xtask check`.
- `factory-pipeline`: `factory/stages/handoff.md` updated to match `code-review`.

## Surface Parity
internal-only: CI review workflow and repository policy documentation change no Desktop GUI, WebAssembly, CLI, OpenAPI, or MCP application behavior.
