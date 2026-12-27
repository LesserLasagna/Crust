# Tasks

## 1. Specification
- [x] Author OpenSpec change `openspec/changes/archive/2026-12-26-claude-review-fallback/` with `## Cross-Spec Impact` and `## Surface Parity`
- [x] Run `scripts/check-spec-first cross-specs`

## 2. TDD & Implementation
- [x] Add failing offline unit tests in `scripts/tests/test_factory_claude_review.py` covering prompt construction, Standards/Spec context loading, Anthropic API error handling, and PR comment posting
- [x] Implement `scripts/claude-review` (read-only Standards + Spec PR diff review via `ANTHROPIC_API_KEY`, posting structured PR comment)
- [x] Update `.github/workflows/droid-review.yml` to run `Claude Code Review Fallback` when Droid fails/skips and `ANTHROPIC_API_KEY` is present, while failing when Droid fails without fallback
- [x] Verify `cargo xtask check` passes workflow trust-boundary rules

## 3. Documentation & Verification
- [x] Update `docs/code-review.md` with the automated CI fallback behavior and `ANTHROPIC_API_KEY` secret note
- [x] Run `python3 -B -m unittest discover -s scripts/tests -p 'test_factory_claude_review.py'` and `scripts/in-container just gate`
