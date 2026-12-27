# Design: Automatic Claude Code Review Fallback

## Workflow Control Flow (`.github/workflows/droid-review.yml`)

1. `Check for the Factory API key` (`id: key`) sets `outputs.present=true` when `secrets.FACTORY_API_KEY` is non-empty.
2. `Check for the Anthropic API key` (`id: anthropic_key`) sets `outputs.present=true` when `secrets.ANTHROPIC_API_KEY` is non-empty.
3. If `steps.key.outputs.present == 'true'`, checkout repo (`persist-credentials: false`), checkout trusted base `.reports/review-base` (`persist-credentials: false`), run preflight, checkout pinned `Factory-AI/droid-action`, patch retarget, and run `Run Droid Auto Review` (`id: droid`, `continue-on-error: true`).
4. If `steps.key.outputs.present != 'true'` and `steps.anthropic_key.outputs.present == 'true'`, check out repo + base (`persist-credentials: false`) so `scripts/claude-review` has repository context.
5. `Run Claude Code Review Fallback` runs when `(steps.key.outputs.present != 'true' || steps.droid.outcome == 'failure') && steps.anthropic_key.outputs.present == 'true'`:
   - Executes `.reports/review-base/scripts/claude-review` with `python3 -I` (during bootstrap before `main` carries it, verifies the exact SHA-256 of `scripts/claude-review`) in read-only mode.
   - Verifies live PR `headRefOid == HEAD_SHA`, reads `AGENTS.md`, `docs/code-review.md`, and `openspec/specs/` strictly from `--trusted-root .reports/review-base`, and fetches the exact GitHub 3-dot PR diff via `gh api`.
   - Calls Anthropic Messages API (`ANTHROPIC_API_KEY`, configurable `CLAUDE_REVIEW_MODEL` defaulting to `claude-sonnet-4-6`) with `MAX_DIFF_CHARS` and `stop_reason != "max_tokens"` checks.
   - Posts the review summary comment on the PR via `gh pr comment`.
6. `Fail if review did not complete` runs when `steps.key.outputs.present == 'true' && steps.droid.outcome != 'success' && steps.claude.outcome != 'success'`:
   - Emits a clear `::notice::` if `ANTHROPIC_API_KEY` is missing, and exits non-zero so a failed Droid review without a completed Claude Code fallback never passes green.

## Trust Boundary

- Trigger remains `pull_request` (never `pull_request_target`).
- Every `actions/checkout` keeps `persist-credentials: false`.
- On fork PRs, GitHub provides neither `FACTORY_API_KEY` nor `ANTHROPIC_API_KEY`, so both skip cleanly with zero secret exposure.
