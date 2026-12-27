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
- [x] 6.3 Merge only the exact verified head by a locally built two-parent merge commit pushed with expected-base compare-and-swap to `refs/heads/main` only and confirm merge readback; verify changed heads, missing approvals, required commit signatures, failed protection, and unavailable downstream CI stop delivery without force-push.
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

## 10. Current review regressions

- [x] 10.1 Isolate trusted host-side intake imports; validate worker manifest path, type, and byte bound before parsing; require unique exact issue and branch identity fields. Add regressions at the existing intake/worker seams.
- [x] 10.2 Run authoritative quality on an isolated committed snapshot with the pinned image and coverage floor at least 90%; give hooks private report output and require applicable exact-head feature-specific tests. Cover hidden build inputs, inherited overrides, and candidate report writes.
- [x] 10.3 Validate review finding lifecycle and durable `securityReviewedHead`; require exact local reviewer path equality and make each GH token smoke assertion independently fatal. Extend existing workflow, forge, and container-smoke suites.
- [x] 10.4 Preserve stage transition reasons and reverify pushed work on recovery; handle main movement during waits; fail closed on merge-target races; share complete PR ownership checks; compare metadata bytes and mode exactly. Extend existing controller/delivery tests.
- [x] 10.5 Handle SIGTERM and timed-out Droid version probes with bounded cleanup of only owned resources. Extend existing readiness process tests.
- [x] 10.6 Run the expanded factory Python suite, feature-pipeline suite, affected timing/process tests five times, `scripts/in-container just gate`, cross-spec checks, strict OpenSpec validation, and intake validation; record final evidence without authorizing task 9.4.

## 11. Independent review follow-up

- [x] 11.1 Fail closed before any GitHub merge request without an atomic destination guarantee; retain verified recovery of separately merged PRs and document the delivery blocker.
- [x] 11.2 Preserve stricter decimal coverage floors and require unique exact branch identity during main recovery and terminal verification.
- [x] 11.3 Cover spec-transition recovery, persisted revision reasons and timed-out probe cleanup at existing public entry points; repeat affected timing tests five times.
- [x] 11.4 Run factory and pipeline suites, spec checks, intake and the complete gate; publish fixes and track missing capabilities without running task 9.4.

## 14. Orphaned factory volumes (#81)

- [x] 14.1 Report unused per-run factory cache volumes as an
  `orphaned-volumes` offline readiness blocker naming each leftover, with
  explicit cleanup remediation; keep the check not-run without a validated
  manifest so untrusted trees trigger no Docker calls.
- [x] 14.2 Add `scripts/factory-volumes list|cleanup`, re-verifying usage at
  removal time and removing only unused volumes matching the strict per-run
  factory naming pattern.
- [x] 14.3 Extend the readiness fake-Docker seam with volume listing, usage
  filtering, and removal; cover interrupted-run leftovers, in-use volumes, and
  unrecognized names through the public CLIs.
- [x] 14.4 Update specification, design, README, and tasks evidence; run the
  factory suites, repeated process tests, and the full gate.

## 15. Bounded revision path on handoff resume (#201)

- [x] 15.1 Route `RevisionNeeded` during implementation `Delivery.quality()` (initial handoff resume and `Delivery.refresh()`) and `Controller.prepare()` partial `score -> handoff` reverification through the shared bounded revision budget, forwarding scorer findings to the `implement` worker, preserving handoff archive/work-item invariants, persisting the attempt count before worker launch, and leaving metadata-only PRs outside the revision loop.
- [x] 15.2 Cover handoff-resume revision success, budget exhaustion without extra worker launches across resumes, partial `score -> handoff` revision recovery, and metadata-only rejection behavior in `scripts/tests/test_factory_delivery.py`.
- [x] 15.3 Run the factory Python suite, `scripts/test-feature-pipeline`, `scripts/check-spec-first cross-specs`, `scripts/openspec validate --all --strict --no-interactive`, and `scripts/in-container just gate`.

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
- Review regression round: the expanded Python factory suite ran 103 tests,
  102 passed and the opt-in real-container worker smoke was skipped
  (270.173 seconds). The offline pipeline CLI suite passed after its fake Git
  learned the committed-snapshot checkout.
- Nine process, cancellation, termination, inherited-lock, deadline,
  external-wait, main-movement and revision-budget cases passed in each of
  five repetitions (45 cases).
- A gate run first failed at repo-checks from a stale `xtask` binary in the
  shared target cache. A regression test now checks the real review workflow,
  and `cargo xtask check` passed after a rebuild.
- Cross-spec consistency (13 specs, 77 requirements), strict OpenSpec
  validation (14 items), and `scripts/factory-intake harden-factory-autonomy`
  passed. Task 9.4 remains unauthorized and not run.
- The final pinned-container gate printed `gate: PASSED, every step ran`,
  with 95.28% line coverage above the unchanged 90% floor.
- Independent review follow-up: automatic merge requests now stop with an
  atomic-destination blocker before any GitHub merge call, and online
  readiness reports `atomic-merge-destination`. Separately merged PRs are
  still recovered through exact-head, main-target and ancestry readback.
- The expanded Python factory suite ran 107 tests; one legacy controller
  fixture lacked the now-required branch identity and was corrected, then
  passed alone. The offline pipeline CLI suite passed all 39 tests.
- Eight affected process, cancellation, deadline, recovery and merge-refusal
  cases passed in each of five repetitions (40 cases).
- Cross-spec consistency (13 specs, 77 requirements), strict OpenSpec
  validation (14 items) and `scripts/factory-intake harden-factory-autonomy`
  passed. The full gate first failed at repo-checks from the stale shared
  `xtask` binary (#80); after rebuilding it printed
  `gate: PASSED, every step ran` with 252 Rust tests and 95.29% line coverage.
- The missing atomic destination guarantee is tracked in #85. Task 9.4 remains
  unauthorized and not run.
- Orphaned factory volumes (#81): the 133-test factory suite passed (one opt-in
  real-container worker smoke skipped), and the two new subprocess volume tests
  passed in each of five repetitions. Real dogfood: readiness blocked on the
  interrupted run's leftover per-run volume, `scripts/factory-volumes cleanup`
  removed exactly it (leaving in-use gate volumes untouched), and readiness
  then passed. Cross-spec consistency (13 specs, 77 requirements), strict
  OpenSpec validation (14 items), and the full pinned-container gate
  (`gate: PASSED, every step ran`, 95.28% line coverage) passed on the pushed
  tip.
- Review evidence and base-bound security receipts (#151): merged into `main`
  at `1764a32` with `finding.severity` / alias validation, `securityReviewedBase`
  enforcement in `completed_review` and `scripts/patch-droid-retarget`, and
  green `verify-droid-retarget` (2,583 upstream Bun tests) and `just gate`.
- Task 9.4 authorized live acceptance (disposable work item
  [#179](https://github.com/LesserLasagna/Crust/issues/179) / `WI-032`,
  tracking [#79](https://github.com/LesserLasagna/Crust/issues/79)):
  - Primary run
    [51802259320](https://github.com/LesserLasagna/Crust/actions/runs/51802259320):
    - Authorization (`board-intake` job
      [160147957638](https://github.com/LesserLasagna/Crust/actions/runs/51802259320/job/160147957638)):
      8s (`14:49:16Z`–`14:49:24Z`; authorize step 3s).
    - Actual admission (`scripts/feature-pipeline start`) ran inside the
      autonomous controller linked below; its individual timing is unavailable.
    - Online readiness & brokered worker isolation (`droid-pipeline` job
      [160148100013](https://github.com/LesserLasagna/Crust/actions/runs/51802259320/job/160148100013)):
      16s (`14:50:12Z`–`14:50:28Z`), `ready=true` (20/20 required checks
      passed; 2 non-required `not-run`: `key-validity`, `end-to-end-delivery`).
    - Autonomous controller (`Run autonomous Droid feature pipeline`, job
      [160148100013](https://github.com/LesserLasagna/Crust/actions/runs/51802259320/job/160148100013)):
      `3480.0s` elapsed (`14:50:31Z`–`15:48:36Z`, stopped at the 58-minute
      total execution deadline): `triage` `99.8s`, `spec` `266.3s`, `implement`
      `207.9s` (commit `926b4e6`); exact-head `gate`, independent `score`
      (approving `926b4e6` and handoff archive commit `0014d4bc`), `handoff`
      (pushing `0014d4bc` and publishing
      [PR #197](https://github.com/LesserLasagna/Crust/pull/197)), and local
      `main`-refresh (`7264efa4`, `main_refresh=1`, stopped before push) ran
      within the remaining `2906.0s` (individual timings for `gate`, `score`,
      and `handoff` are unavailable because `scripts/factorylib/controller.py`
      only records `stage_seconds` for worker stages).
  - Hosted [PR #197](https://github.com/LesserLasagna/Crust/pull/197) checks on
    `0014d4bc`:
    - `gate`: `5m49s`
      ([job 160167472010](https://github.com/LesserLasagna/Crust/actions/runs/51808395307/job/160167472010))
    - `droid-review` (current-head code/security review): `6m22s`
      ([job 160167471306](https://github.com/LesserLasagna/Crust/actions/runs/51808395111/job/160167471306),
      [summary comment](https://github.com/LesserLasagna/Crust/pull/197#issuecomment-8070118343),
      2 P2 findings: bare cleanup guidance bypassing exact-name readiness
      remediation, overstated label-audit claim in archived `design.md`)
    - `analyze` / `CodeQL`: `5m45s`
      ([job 160167471221](https://github.com/LesserLasagna/Crust/actions/runs/51808395234/job/160167471221))
      / `2s`
      ([check 160169838143](https://github.com/LesserLasagna/Crust/runs/160169838143))
    - `test-pipeline`: `11m49s`
      ([job 160167471546](https://github.com/LesserLasagna/Crust/actions/runs/51808395132/job/160167471546));
      `verify-droid-retarget`: `2m52s`
      ([job 160167471903](https://github.com/LesserLasagna/Crust/actions/runs/51808395132/job/160167471903))
  - Three same-issue resumes each re-ran the full gate and both scorers on
    `0014d4bc` (per-stage timings unavailable; `stage_seconds` empty) and
    blocked on `"code-quality, spec-conformance requires revision"` because
    handoff-stage resume revalidates quality without a revision path
    ([#201](https://github.com/LesserLasagna/Crust/issues/201)):
    - [51809775499](https://github.com/LesserLasagna/Crust/actions/runs/51809775499)
      (controller `553.5s`, job `10m34s`)
    - [51812579506](https://github.com/LesserLasagna/Crust/actions/runs/51812579506)
      (controller `703.7s`, job `13m13s`)
    - [51814770058](https://github.com/LesserLasagna/Crust/actions/runs/51814770058)
      (controller `771.5s`, job `14m18s`)
  - Not run: protected implementation merge, metadata merge, main readback,
    issue closure, and cleanup. Issue
    [#179](https://github.com/LesserLasagna/Crust/issues/179) remains open at
    `stage:handoff` with
    [PR #197](https://github.com/LesserLasagna/Crust/pull/197) open; task 9.4
    stays incomplete (`[ ]`).
- Bounded revision path on handoff resume (#201): 14 new offline handoff-resume,
  main-refresh interruption, partial-recovery, legacy branch-local identity,
  quota-pause, work-item uniqueness, invariant, and metadata-exclusion delivery
  tests in `scripts/tests/test_factory_delivery.py`, along with
  `test_factory_controller.py` (20 passed), `test_factory_worker.py` (15 passed,
  1 opt-in real-container smoke skipped), `scripts/test-feature-pipeline`
  (41/41), `scripts/check-spec-first cross-specs` (14 specs, 134 requirements),
  `scripts/openspec validate --all --strict --no-interactive` (16/16), and
  `scripts/in-container just gate` (`gate: PASSED, every step ran`, 92.22% line
  coverage) all passed.

## 12. Atomic merge destination (#85)

- [x] 12.1 Delivery merges through a locally built merge commit (verified head
  tree, parents current main and verified head) pushed without force to
  `refs/heads/main` only; a non-fast-forward rejection revalidates, any other
  rejection fails closed, and a crash between accepted update and readback
  resumes through the ancestry check.
- [x] 12.2 Online readiness reports `atomic-merge-destination` as passed only
  from real remote evidence that the controller identity may update
  `refs/heads/main` under every active pull-request ruleset.
- [x] 12.3 Offline tests prove a retarget race cannot merge into another branch,
  a rejected ref update retries through bounded refresh, and separately merged
  PRs are still recovered.
- [x] 12.4 Specification, README, and tasks evidence updated; full gate
  (`gate: PASSED, every step ran` on the pushed tip) and five repetitions of
  the process tests pass.

## 13. Brokered worker inference (#78)

- [x] 13.1 Implement `scripts/factorylib/broker.py`: a per-run HTTPS CONNECT
  credential-injecting broker (Python stdlib + OpenSSL from the pinned
  `rust-devcontainer` image) with an ephemeral per-run CA, allowlisted Factory
  hosts only, per-run disposable session token exchange, and bounded cleanup of
  the broker container, internal network, and ephemeral certificates.
- [x] 13.2 Wire `scripts/factorylib/worker.py` so tool-capable workers join
  only the per-run `--internal` Docker network, receive `HTTPS_PROXY`/
  `HTTP_PROXY`, `NODE_EXTRA_CA_CERTS`/`SSL_CERT_FILE`, and the disposable
  session token (never the upstream `FACTORY_API_KEY`), and fail closed with
  no direct-key fallback if broker setup or verification fails.
- [x] 13.3 Update `scripts/factorylib/readiness.py` so
  `worker-inference-isolation` verifies the brokered internal-network
  topology without a model request, and lift the static autonomy block in
  `.github/workflows/feature-pipeline.yml`.
- [x] 13.4 Offline tests prove a worker cannot read the upstream key, cannot
  connect directly or via broker CONNECT to non-allowlisted hosts, and cleans
  up broker resources on exit or cancellation; specification, README, and tasks
  evidence updated; full gate and repeated process tests pass.
