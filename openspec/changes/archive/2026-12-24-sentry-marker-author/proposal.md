# Proposal: Verify Author Association on Sentry Marker Matching (`#170`)

## Why

Public GitHub issue `#170`: `scripts/sentry-issues` matched `<!-- sentry-issue: <id> -->` HTML comment markers across all non-PR issues without checking who authored them. An untrusted user could open an issue containing `<!-- sentry-issue: <id> -->` (especially with a lower issue number than the real tracking issue) to hijack future updates or cause the sync to edit or reopen an attacker-controlled issue.

## What Changes

- Update the `gh api --paginate` jq filter in `scripts/sentry-issues` so `<!-- sentry-issue: <id> -->` markers are matched only when `author_association` is `OWNER`, `MEMBER`, or `COLLABORATOR`, or when `user.login` is `github-actions[bot]`.
- Update `scripts/test-sentry-issues` stub `gh issue create` to record `author_association: "NONE"` and `user.login: "github-actions[bot]"`, and add offline test cases verifying:
  - Untrusted markers (`NONE`, `FIRST_TIME_CONTRIBUTOR`, `CONTRIBUTOR`, and missing/null author metadata) are ignored cleanly (never edited or reopened, even when lower-numbered than a trusted tracking issue).
  - Trusted markers (`OWNER`, `MEMBER`, `COLLABORATOR`, and `github-actions[bot]`) continue to match and update in place.

## Cross-Spec Impact

- `error-insight`: modifies `Requirement: Duplicate Events Update the Existing Issue` to require trusted author verification when matching Sentry markers, and adds `## Surface Parity` (`internal-only`).
- All other specs: unchanged.

## Surface Parity

- `internal-only:` sync script (`scripts/sentry-issues`) and offline test suite (`scripts/test-sentry-issues`); exposes no runtime Desktop GUI (`crust-app`), WebAssembly (`wasm32`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`) behavior.
