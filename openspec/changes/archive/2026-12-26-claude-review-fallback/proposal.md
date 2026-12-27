# Proposal: Automatic Claude Code Review Fallback on Droid Quota/Limit

## Problem

When `Factory-AI/droid-action` in `.github/workflows/droid-review.yml` reaches its 5-hour usage limit (`DROID_ERROR_CODE: usage_limit`), turn-budget limit, or `FACTORY_API_KEY` is unavailable, the `Droid Auto Review` job fails (or skips when no key is set) without automatically running the documented **Claude Code** fallback review.

## Proposed Change

- Add an automatic **Claude Code** review fallback to `.github/workflows/droid-review.yml` backed by a self-contained, offline-tested helper (`scripts/claude-review` + `scripts/tests/test_factory_claude_review.py`).
- When `Run Droid Auto Review` fails (or `FACTORY_API_KEY` is unset) and `ANTHROPIC_API_KEY` is configured, `.github/workflows/droid-review.yml` runs `scripts/claude-review` in read-only mode across **Standards** (`AGENTS.md`, `docs/code-review.md`) and **Spec** (`openspec/`) axes on the PR diff and posts a structured review summary comment on the PR.
- If `ANTHROPIC_API_KEY` is not configured, emit a clear `::notice::` explaining the fallback was skipped and fail the job if Droid failed (never treating a skipped/failed review as an approval).
- Preserve the existing `pull_request` + `persist-credentials: false` trust boundary and trusted-base script execution pattern.

## Cross-Spec Impact

- **`code-review`**: Adds `Automated Claude Code Review Fallback` requirement and updates `Mandatory Droid or Claude Code Review Before Merge` scenario coverage.
- **`quality-gate`**: `cargo xtask check` continues validating `pull_request` triggers, `persist-credentials: false`, `automatic_review: true`, and `Factory-AI/droid-action` pin parity unchanged.

## Surface Parity

- `internal-only`: GitHub Actions CI workflows, review helper script, and documentation (`.github/workflows/droid-review.yml`, `scripts/claude-review`, `docs/code-review.md`, `openspec/specs/code-review/spec.md`). No impact on Desktop GUI (`crust-app`), WebAssembly (`wasm32`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`).
