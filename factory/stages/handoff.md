# Stage: Handoff

Controller-only delivery contract, not a privileged model stage.
Finish one work item end-to-end before starting another (`board.maxInFlight: 1`).

## Procedure

1. **Prepare completion artifacts**: verify the work item's unique sequential
   `WI-NNN` identity, archive the completed OpenSpec change, and strictly
   validate it. Keep the work item at `handoff` until implementation is merged.
2. **Verify the committed tip**: merge current `origin/main` into the feature
   branch when needed, run the feature-specific offline tests and full gate
   (`gate: PASSED, every step ran`), and obtain exact-head independent scorer
   evidence. Numeric scores alone do not replace that evidence.
3. **Open Ready by default (`board.prDefaultState: ready`)**: create or reuse a
   non-draft implementation PR referencing the issue without closing it.
   Keep genuinely uncertain work draft and blocked from delivery.
4. **Obtain independent review (`gates.independent_review`)**: require
   current-head CI and trusted completed code/security review with executed
   preflight and review steps. If Droid skips or hits quota, follow the
   independent Standards and Spec review procedure in
   [Code review](../../docs/code-review.md#when-droid-is-unavailable-or-skipped).
   Post its summary on the PR. The controller still requires verifiable trusted
   review evidence; a fallback comment alone cannot satisfy its delivery guard.
5. **Resolve findings and merge implementation**: fix valid findings, rerun
   affected validation, and reply to every review thread under the policy in
   [Code review](../../docs/code-review.md#responding). Wait for current-head
   CI, resolved threads, `main`-bound review evidence, and all required PR
   approvals. Deliver only the verified head onto verified `origin/main` via a
   non-force locally built merge commit to `refs/heads/main`. A moved main
   requires a normal feature-branch merge and fresh validation within policy.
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
