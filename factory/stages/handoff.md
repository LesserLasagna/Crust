# Stage: Handoff

Finalize one approved feature item end-to-end across the board (`WIP = 1`).
Never start the next item until the active item is merged into `main`, synced,
`stage:done`, and closed.

## Procedure

1. **Enforce serial delivery (`board.maxInFlight: 1`)**: finish the current work
   item completely to `stage:done` and `CLOSED` before starting another.
2. **Prepare completion artifacts and sync with `origin/main`**: merge
   `origin/main` into the feature branch cleanly, verify
   `factory/work-items/WI-NNN-*.md` has a unique sequential ID and `done` status,
   ensure any active OpenSpec change is archived (`scripts/openspec archive`) and
   strictly validated, and include any PR-supplied workflow files before final
   checks.
3. **Run the gate locally**: verify `scripts/in-container --no-fetch just gate`
   prints `gate: PASSED, every step ran`, confirm `scripts/build-wasm` passed
   when `crust-core`/`crust-app`/`web/` changed, confirm docs and auto-wiki
   (`scripts/build-wiki` + `scripts/test-build-wiki`) are synchronized when
   behavior/tools/workflows changed, and run any feature-specific offline test
   suite.
4. **Open Ready by default (`board.prDefaultState: ready`)**: create or mark the
   pull request ready for review (`--draft` only when genuine unresolved
   uncertainty remains).
5. **Obtain a Droid or Claude Code review (`gates.independent_review`)**:
   - Check `.github/workflows/droid-review.yml` (`Droid Auto Review`) on the
     final PR head commit (which re-runs on `synchronize`).
   - Every PR MUST have a completed **Droid** or **Claude Code** review on its
     final head before merge. A skipped, superseded, or failed run or generic
     subagent alone is not an approval.
   - If Droid skips or fails on usage quota, turn budget, or availability, run
     a read-only **Claude Code** review along both **Standards** (`AGENTS.md`,
     `docs/code-review.md`) and **Spec** (GitHub issue, archived OpenSpec
     change, work item) axes, fix valid findings, and post a concise summary
     comment on the PR. Never merge without either Droid or Claude Code review.
6. **Resolve findings and CI**: fix every valid finding in a Conventional Commit
   with zero AI attribution, re-run `just gate`, and push. Reply to every
   review thread following `docs/code-review.md` (resolving fixed or
   out-of-scope threads while leaving disputed threads for the maintainer), and
   wait for CI (`gate`, `CodeQL`, `openspec`, and offline test workflows) plus
   any remaining thread resolution before merging.
7. **Merge and sync `main`**: confirm the PR already carries the OpenSpec
   archive (when applicable) and `done` work item, merge the PR
   (`gh pr merge <PR> --merge --delete-branch`), fast-forward local `main`, and
   delete the local feature branch.
8. **Close out the board**:
   - Run `FACTORY_PROJECT_NUMBER=4 scripts/feature-pipeline advance <issue> --to done --slug <slug> --reason "Merged PR #<PR>"`.
   - Ensure the issue is `CLOSED` (recording any external SaaS or UI follow-up
     steps in its closing comment).
   - Verify `scripts/feature-pipeline audit-labels --all --state all` exits `0`.
