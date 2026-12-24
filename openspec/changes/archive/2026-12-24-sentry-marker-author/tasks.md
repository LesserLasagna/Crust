# Tasks: Verify Author Association on Sentry Marker Matching (`#170`)

- [x] Update `openspec/specs/error-insight/spec.md` and archive `openspec/changes/archive/2026-12-24-sentry-marker-author/`.
- [x] Restrict `<!-- sentry-issue: <id> -->` marker matching in `scripts/sentry-issues` to `author_association` in `("OWNER", "MEMBER", "COLLABORATOR")` or `user.login == "github-actions[bot]"`.
- [x] Add offline regression tests in `scripts/test-sentry-issues` covering untrusted (`NONE`, `FIRST_TIME_CONTRIBUTOR`, `CONTRIBUTOR`, missing/null) and trusted (`OWNER`, `MEMBER`, `COLLABORATOR`, `github-actions[bot]`) issue authors.
- [x] Verify `scripts/test-sentry-issues`, OpenSpec validation, and `GATE_SNAPSHOT=1 RDC_TARGET_VOLUME=crust-swarm-sentry scripts/in-container just gate`.
