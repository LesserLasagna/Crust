# Tasks: Verify Author Association on Sentry Marker Matching (`#170`)

- [x] Update `openspec/specs/error-insight/spec.md` and archive `openspec/changes/archive/2026-12-24-sentry-marker-author/`.
- [x] Restrict `<!-- sentry-issue: <id> -->` marker matching in `scripts/sentry-issues` to `author_association` in `("OWNER", "MEMBER", "COLLABORATOR")` or `user.login == "github-actions[bot]"`.
- [x] Verify `GH_TOKEN` creator identity before opening new issues in non-dry-run mode and document supported credentials in `scripts/sentry-issues` (rejecting custom GitHub App tokens outside Actions and non-write users).
- [x] Add offline regression tests in `scripts/test-sentry-issues` covering untrusted (`NONE`, `FIRST_TIME_CONTRIBUTOR`, `CONTRIBUTOR`, missing/null) and trusted (`OWNER`, `MEMBER`, `COLLABORATOR`, `github-actions[bot]`) issue authors, plus creator-identity checks.
- [x] Verify `scripts/test-sentry-issues`, OpenSpec validation, and `GATE_SNAPSHOT=1 RDC_TARGET_VOLUME=crust-swarm-sentry scripts/in-container just gate`.
