## 1. Execution prerequisites and contracts

- [x] 1.1 Smoke the exact Droid binary in the pinned capability-free worker container with a fresh HOME and no forge credentials or Docker socket; verify execution compatibility without a model request and document a blocker if it fails, without installing tools.
- [x] 1.2 Add the bounded manifest reader and versioned `factory/runtime-policy.json`; verify fixtures reject duplicate fields, unsupported syntax, escaped paths, broken worker/scorer references, inconsistent stage mappings, and mismatched image pins without changing schemaVersion.
- [x] 1.3 Add strict controller state/result schemas using existing Bash, Python standard-library, and jq tools; verify malformed JSON, wrong identity/head, unknown fields, and fabricated completion evidence fail validation.

## 2. Readiness reporting

- [x] 2.1 Implement offline `scripts/factory-readiness` with human/JSON output and mode-specific exit status; verify command, preflight, pin, and contract failures produce named passed/blocked/not-run checks and remediation without mutations.
- [x] 2.2 Add read-only online checks for effective identity, repository/PR access, Project #4 access, branch protection, workflow triggers, and downstream CI capability; verify missing access and skipped/stale review evidence cannot become passes, and disabled queued auto-merge alone is not a blocker.
- [x] 2.3 Separate secret metadata, authenticated key validity, and end-to-end delivery evidence; verify default readiness makes no model request, the explicit smoke performs no tool/forge mutation, and reports never contain credentials or raw issue payloads.

## 3. Authorized, idempotent admission

- [x] 3.1 Share actor authorization before any workflow admission or board mutation; verify unauthorized label events launch no worker and perform no issue/project/branch/PR writes.
- [x] 3.2 Make `feature-pipeline start` reuse deterministic issue/slug/work-item/branch identity and one checkpoint comment; verify fresh, repeated, and partially initialized admission preserves existing files and completes only missing operations.
- [x] 3.3 Require configured project admission readback; verify add/read failures stop worker launch, report an explicit blocker, and resume without duplicate project items.
- [x] 3.4 Add sanitized local checkpoints, validated remote recovery, and one repository/issue lock across manual and label events; verify concurrent admission creates one execution and recovery rejects stale or forged success records.

## 4. Stage guards and isolated workers

- [x] 4.1 Preserve public CLI shapes while enforcing the strict stage machine and same-stage replay; verify all valid forward/revision/blocked-recovery paths, invalid jumps, and conflicting labels leave exactly the expected remote state.
- [x] 4.2 Split monolithic execution into controller-owned stage workers in disposable checkouts; verify issue-injected privileged instructions cannot expose forge credentials or authorize unrelated controller actions.
- [x] 4.3 Verify triage scope/identity, complete spec artifacts through `scripts/factory-intake`, and implement commit/artifact postconditions; verify zero-exit workers with missing, malformed, or mismatched output cannot advance.
- [x] 4.4 Bind full-gate evidence to the current tip and require `gate: PASSED, every step ran`; verify incomplete gate output, failure, missing marker, and a changed commit block score admission.
- [x] 4.5 Run independent scorer contexts and validate approve verdicts, evidence, and finite scores in `[0,1]` at least `0.8` for the exact head; verify boundaries, NaN/infinity, scores above one, missing/stale results, and legacy numeric flags cannot bypass autonomous delivery guards.

## 5. Bounded execution and recovery

- [x] 5.1 Enforce revision, main-refresh, external-wait, and total-deadline budgets from runtime policy; verify exhausted budgets stop further launches and record a recovery step within the workflow deadline.
- [x] 5.2 Terminate and reap only owned processes on failure, timeout, and cancellation; verify cancellation before/after spawn and during waits prevents later merge/completion and leaves no owned child running.
- [x] 5.3 Make remote mutation failures explicit and recoverable; verify checkpoint/label/comment/push failures never produce success and partial-write retries use authoritative forge readback.
- [x] 5.4 Persist sanitized run timing, attempts, evidence links, and blockers in local/CI reports; verify interrupted hosted runs resume the last verified remote checkpoint without promising recovery of unpublished edits.

## 6. Protected implementation delivery

- [x] 6.1 Create or reuse a non-draft implementation PR with archived specs, handoff work-item metadata, and a non-closing issue reference; verify repeated handoff reuses the PR and cannot close the issue early.
- [x] 6.2 Validate current-head required CI, scorer records, resolved findings/threads, and trusted Droid run/summary identity with both code and security results; verify skipped jobs, forged summaries, pending/stale runs, and missing security results block merging.
- [x] 6.3 Merge only the exact verified head by protected immediate squash and confirm merge readback; verify changed heads, failed protection, and unavailable downstream CI stop delivery without direct main push, force-push, or admin bypass.
- [x] 6.4 Integrate a moved main through a normal feature-branch update and bounded revalidation; verify every new head invalidates old gate/scorer/review evidence and exhausted refresh retries retain a recoverable PR.

## 7. Post-merge finalization

- [x] 7.1 Create or reuse a metadata-only PR from current main after implementation merge; verify only the expected work-item done metadata changes and the same protected validation/review/merge rules apply.
- [x] 7.2 Require metadata merge, main readback, and strict specs before stage:done and issue closure; verify unmerged code, stalled metadata, and failed readback remain nonterminal and finalization resumes without reimplementation.
- [x] 7.3 Clean only verified resources owned by this issue; verify unrelated files/branches/worktrees survive and partially delivered work remains recoverable.

## 8. CI, documentation, and governance

- [x] 8.1 Wire the controller and readiness into `feature-pipeline.yml` with shared authorization and repository/issue concurrency; verify workflow fixtures reject mutation-before-authorization and workflow-suppressing token fallback.
- [x] 8.2 Update Droid review triggers for synchronize, minimal check/package permissions, authenticated pinned-image access, and explicit container preflight; verify actionlint and workflow tests cover the observed check API 403 and image-auth failure without accepting skipped reviews.
- [x] 8.3 Align manifest, stage/worker/scorer prompts, `factory/README.md`, and runner documentation with controller-owned evidence and two-PR delivery; verify references resolve and document stricter done semantics, existing draft/handoff recovery, deadlines, and rollback.
- [x] 8.4 Preserve installed intake for explicitly authorized ticket creation and same-issue resume/redispatch; verify no spontaneous backlog selection, unapproved dependency changes, tool installation, coverage relaxation, or forge-setting changes occur.

## 9. Integrated validation and authorized acceptance

- [x] 9.1 Extend the existing offline suite with fake forge/workers/gate/scorers covering every scenario in both delta specs through real CLI entry points; verify no network or credentials are needed and all existing callers remain covered.
- [x] 9.2 Run process, timing, signal, and concurrency cases 5 to 10 times with bounded waits; verify no flaky results, orphaned children, duplicate execution, or unauthorized late mutations.
- [x] 9.3 Run `scripts/in-container just gate` and `scripts/openspec validate --all --strict` on the final implementation; verify the full-gate completion marker and strict validation pass without bypassing hooks or weakening checks.
- [ ] 9.4 After explicit authorization for a disposable live work-item, exercise actual admission, worker isolation, full gate, current-head code/security review, protected implementation merge, metadata merge, main readback, issue closure, and cleanup; record links/timings and label unavailable steps not-run rather than dispatching arbitrary backlog work.

## Verification evidence

- Final Python factory suite: 91 tests, 90 passed and one opt-in real-container
  worker smoke skipped. The suite completed in 203.708 seconds. An initial
  120-second outer command deadline was insufficient; the verbose bounded run
  completed, as did the final run after all source changes.
- Offline pipeline CLI: all 39 tests passed in each of five repetitions
  (195 cases), including exactly one WIP scan for an unstaged run and the
  occupied-slot no-project-mutation guarantee.
- Eight process, cancellation, timeout, inherited-lock, total-deadline and
  persisted-revision-budget cases passed in each of five repetitions
  (40 cases). These include a real pidfd at descriptor 1024 or higher.
- The readiness CLI passed real pinned-image preflight using disposable
  dependency/build caches and reports. The only required blocker remained
  worker-inference-isolation; no authenticated model request was made.
- The pinned Droid action's lifecycle, same-head planner, identical-diff guard
  and security reuse predicate reproduced the retarget skip before the exact
  workflow patch and passed afterward. The harness also preserves ordinary
  synchronize reuse. The upstream Bun suite was not run because Bun is not
  provisioned locally; no runtime installation repair was attempted.
- Workflow governance tests passed, including rejection of unpinned, missing,
  unrelated, late and other-event-only local reviewer checkouts.
- After integrating current main, the full pinned-container gate printed
  `gate: PASSED, every step ran`: all 251 Rust tests passed and line coverage
  was 95.27%, above the unchanged 90% floor.
- `scripts/test-spec-first`, cross-spec consistency (10 specs, 69 requirements),
  strict OpenSpec validation (11 items), and
  `scripts/factory-intake harden-factory-autonomy` passed after integration.
- The earlier opt-in real-container worker smoke passed separately with
  `FACTORY_REAL_WORKER_SMOKE=1`, without a model request. This final default
  suite did not repeat that optional smoke.
- Task 9.4 is not run. Offline delivery fakes and real-container isolation do
  not establish actual inference, hosted review, or two-PR delivery acceptance.
