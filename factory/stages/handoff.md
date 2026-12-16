# Stage: Handoff

Controller-only delivery contract, not a privileged model stage.

## Procedure
1. Archive the completed change and keep the work-item at `handoff`.
2. Verify the exact committed tip with the full gate and independent scorers.
3. Create or reuse a non-draft implementation PR referencing the issue without
   closing it. Require current-head CI and a trusted completed code/security
   review with executed preflight and review steps, and resolved threads.
4. Merge only that verified head by protected immediate squash. A moved main
   requires a normal feature-branch merge and fresh validation within policy.
5. Deliver only the work-item's `done` metadata in a second protected PR from
   current main. Verify both merges, strict specs, and main metadata before
   applying `stage:done`, closing the issue, and cleaning owned scratch resources.

The controller preserves open PRs and checkpoints on failure. Neither workers
nor the controller push directly to main or bypass repository protection.
