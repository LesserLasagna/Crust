# Tasks: Automated Code Review on Pull Requests (`automated-pr-review`)

## 1. Gate Check (`crates/xtask`)
- [x] Add `crates/xtask/src/workflows.rs` with trigger parsing, step splitting, and the three `workflows` rules from `design.md`.
- [x] Wire the check into `cargo xtask check` (`crates/xtask/src/main.rs`, `crates/xtask/src/lib.rs`).
- [x] Unit tests: every `on:` form, `pull_request_target` and `pull_request_review` distinctions, comments ignored, both checkout step forms, `persist-credentials: true` and missing settings, non-`pull_request` checkouts, reviewer only outside `pull_request`, empty tree, unreadable file.

## 2. Workflow and Documentation
- [x] Document the trust boundary of `.github/workflows/droid-review.yml` in `docs/code-review.md` (the workflow itself is unchanged).
- [x] Add `docs/code-review.md` and link it from `AGENTS.md` and `README.md`.

## 3. Verification and Archive
- [x] Run `scripts/factory-intake automated-pr-review`, `scripts/in-container just gate`, and `scripts/openspec validate --all --strict --no-interactive`.
- [x] Archive `automated-pr-review` into the `code-review` living spec via `scripts/openspec archive automated-pr-review --yes`.
