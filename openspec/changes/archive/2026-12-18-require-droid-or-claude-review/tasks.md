# Tasks: Require Droid or Claude Code Review on Every PR Head

- [x] Add `synchronize` to `.github/workflows/droid-review.yml`.
- [x] Update `openspec/specs/code-review/spec.md` (`synchronize` + mandatory Droid or Claude Code review before merge).
- [x] Update `docs/code-review.md`, `AGENTS.md`, and `factory/stages/handoff.md`.
- [x] Verify `scripts/check-spec-first cross-specs`, `scripts/openspec validate --all --strict --no-interactive`, `scripts/test-build-wiki`, and `just gate`.
- [x] Dogfood on this PR: obtain a completed Droid Auto Review or Claude Code review on the final head before merging.
