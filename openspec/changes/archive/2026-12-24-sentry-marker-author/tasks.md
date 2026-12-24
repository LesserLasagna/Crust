# Tasks: Verify Author Association on Sentry Marker Matching (`#170`)

- [x] Update `openspec/specs/error-insight/spec.md` and archive `openspec/changes/archive/2026-12-24-sentry-marker-author/`.
- [x] Share `gh_trusted_marker_author_jq` and `gh_check_repo_write` via `scripts/lib/github-trust.sh` across `scripts/sentry-issues` and `scripts/feature-pipeline`.
- [x] Restrict `<!-- sentry-issue: <id> -->` marker matching in `scripts/sentry-issues` to `github-actions[bot]` or `OWNER`/`MEMBER`/`COLLABORATOR` with verified effective `admin`/`maintain`/`write` permission (failing closed on lookup failure).
- [x] Verify `GH_TOKEN` creator identity before opening new issues in non-dry-run mode and document supported credentials in `scripts/sentry-issues` (rejecting custom GitHub App tokens outside Actions and non-write users).
- [x] Add offline regression tests in `scripts/test-sentry-issues` covering untrusted, read-only `MEMBER`, null-login `OWNER`, permission-lookup failures, trusted authors, `github-actions[bot]` bypassing collaborator lookup, and creator-identity checks; verify `scripts/test-feature-pipeline`.
- [x] Verify `scripts/test-sentry-issues`, OpenSpec validation, and `GATE_SNAPSHOT=1 RDC_TARGET_VOLUME=crust-swarm-sentry scripts/in-container just gate`.
