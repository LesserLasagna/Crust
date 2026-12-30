# Stage: Handoff

Controller-only delivery contract, not a privileged model stage.
Finish one work item end-to-end before starting another (`board.maxInFlight: 1`).

## Procedure

1. **Prepare completion artifacts**: verify the work item's unique sequential
   `WI-NNN` identity, archive the completed OpenSpec change, and strictly
   validate it. Keep the work item at `handoff` until implementation is merged.
2. **Verify the committed tip**: merge current `origin/main` into the feature
   branch when needed, run the feature-specific offline tests, full gate
   (`gate: PASSED, every step ran`), `scripts/build-wasm` when
   `crust-core`/`crust-app`/`web/` changed, and docs/auto-wiki checks
   (`scripts/build-wiki` + `scripts/test-build-wiki`) when behavior, tools, or
   workflows changed, and obtain exact-head independent scorer evidence. Numeric
   scores alone do not replace that evidence.
3. **Open Ready by default (`board.prDefaultState: ready`)**: create or reuse a
   non-draft implementation PR referencing the issue without closing it.
   Keep genuinely uncertain work draft and blocked from delivery.
4. **Obtain independent Droid or Claude Code review (`gates.independent_review`)**:
   when the PR is in `In Review` and the local `claude` CLI is available, run
   read-only Claude Opus `/claude-toolkit:lean-review` via
   `scripts/pr-lean-review <pr>` (`just lean-review <pr>`) to post marked review
   comments on the PR (`<!-- crust-lean-review:v1 head=<sha> base=<base> status=<clean|findings> -->`).
   Require current-head CI and a completed trusted code/security review on the
   final PR head with executed preflight and review steps. If Droid skips or
   fails on usage quota, turn budget, or availability, follow the mandatory
   read-only **Claude Code** review procedure along Standards and Spec axes in
   [Code review](../../docs/code-review.md#when-droid-is-unavailable-or-skipped)
   and post its summary on the PR. A skipped, superseded, or failed run or
   generic subagent alone is not an approval; the controller still requires
   verifiable trusted review evidence and a fallback comment alone cannot
   satisfy its delivery guard.
5. **Resolve findings and merge implementation**: fix valid findings, rerun
   affected validation, and reply to every review thread under the policy in
   [Code review](../../docs/code-review.md#responding). Run
   `scripts/check-pr-comments <pr>` (`just check-pr-comments <pr>`) to
   mechanically confirm zero unresolved threads, no `CHANGES_REQUESTED`, and no
   unaddressed current-head lean-review or fallback blocking findings. Wait for
   current-head CI, resolved threads, `main`-bound review evidence, and all
   required PR approvals. Deliver only the verified head onto verified
   `origin/main` via a non-force locally built merge commit to
   `refs/heads/main`. A moved main requires a normal feature-branch merge and
   fresh validation within policy.
6. **Deliver completion metadata**: create a second protected PR from current
   main containing only the work item's `done` metadata. Apply the same review,
   validation, approval, and protected atomic delivery requirements. Verify both
   merges, strict specs, and done metadata on current main through
   `factory-delivery done` before applying `stage:done` or closing the issue.
7. **Close out the board**: sync the delivery checkout to main without changing
   another worktree, confirm the issue is `CLOSED`, and run
   `scripts/feature-pipeline audit-labels --all --state all` and
   `scripts/feature-pipeline audit-project --owner LesserLasagna --project 4`.
   Record external SaaS or UI follow-up in the closing comment and clean only
   owned scratch resources after verified finalization.

The controller preserves open PRs and checkpoints on failure. Workers never push
directly to main or bypass protection. The controller uses its verified ruleset
bypass solely for the non-force atomic `refs/heads/main` merge commit after all
required checks, reviews, threads, and PR approvals pass.
