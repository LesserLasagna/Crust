# Proposal: Verify Author Association on Sentry Marker Matching (`#170`)

## Why

Public GitHub issue `#170`: `scripts/sentry-issues` matched `<!-- sentry-issue: <id> -->` HTML comment markers across all non-PR issues without checking who authored them. An untrusted user could open an issue containing `<!-- sentry-issue: <id> -->` (especially with a lower issue number than the real tracking issue) to hijack future updates or cause the sync to edit or reopen an attacker-controlled issue.

## What Changes

- Add shared `scripts/lib/github-trust.sh` providing `gh_trusted_marker_author_jq` (null-safe `OWNER`/`MEMBER`/`COLLABORATOR` or `github-actions[bot]` predicate) and `gh_check_repo_write` (collaborator permission lookup and `admin|maintain|write` classification with exit codes `0`/`1`/`3`), reused by both `scripts/sentry-issues` and `scripts/feature-pipeline` (`read_checkpoint` and `cmd_authorize`).
- Update `scripts/sentry-issues` so `<!-- sentry-issue: <id> -->` marker matching filters with `gh_trusted_marker_author_jq` AND verifies effective `admin`/`maintain`/`write` repository permission (cached per run) for every non-Actions marker author, failing closed if permission lookup fails.
- Guard issue creation in `scripts/sentry-issues` (non-dry-run) with `ensure_trusted_creator`, reusing `gh_check_repo_write` (cached) and verifying `GH_TOKEN` is `github-actions[bot]` (or the Actions `GITHUB_TOKEN` when `GITHUB_ACTIONS=true` and `GET /user` returns HTTP 403 / `Resource not accessible by integration`) or a user with `admin`, `maintain`, or `write` permission on the repository, and document supported credentials in the script header.
- Update `scripts/test-sentry-issues` stub `gh issue create` to record `author_association: "NONE"` and `user.login: "github-actions[bot]"`, stub `gh api user` and per-actor `repos/*/collaborators/*/permission`, clear inherited `GITHUB_ACTIONS`, and add offline test cases verifying:
  - Untrusted markers (`NONE`, `FIRST_TIME_CONTRIBUTOR`, `CONTRIBUTOR`, missing/null author metadata, `OWNER` with null user, and read-only/triage/none org `MEMBER`) are ignored cleanly (never edited or reopened, even when lower-numbered than a trusted tracking issue); permission lookup failures fail closed without opening duplicates.
  - Trusted markers (`OWNER`, `MEMBER`, `COLLABORATOR` with write/maintain/admin, and `github-actions[bot]` without triggering a collaborator lookup) continue to match and update in place.
  - Unsupported creator identities (standalone custom GitHub App token HTTP 403, custom bot login, transient HTTP 500 in Actions, `triage`/`read`/`none` user, permission lookup failure) fail before creating any issue, while `GITHUB_ACTIONS=true` HTTP 403 and `write`/`maintain`/`admin` users succeed.

## Cross-Spec Impact

- `error-insight`: modifies `Requirement: Duplicate Events Update the Existing Issue` to require trusted author verification when matching Sentry markers, adds `Requirement: Supported Creator Identity Before Opening Issues`, and adds `## Surface Parity` (`internal-only`).
- All other specs: unchanged.

## Surface Parity

- `internal-only:` sync script (`scripts/sentry-issues`) and offline test suite (`scripts/test-sentry-issues`); exposes no runtime Desktop GUI (`crust-app`), WebAssembly (`wasm32`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`) behavior.
