## MODIFIED Requirements

### Requirement: Feature Pipeline Label Trigger and Board Initialization
`scripts/feature-pipeline start` SHALL initialize only an explicitly authorized issue, preserve existing work-item/change files, assign `stage:triage` only when no stage exists, and reuse its checkpoint comment. Repeated admission SHALL reuse the same issue, slug, work-item, branch, and PR rather than duplicate work.

#### Scenario: Initialize pipeline on labeled issue
- GIVEN an authorized open issue `#10` without a stage label
- WHEN `scripts/feature-pipeline start 10 --slug my-feature --apply-label` runs
- THEN the trigger and triage labels are applied, one checkpoint comment is posted, and requested scaffolding is created without overwriting files

#### Scenario: Replay admission after partial initialization
- GIVEN a matching existing checkpoint and partially created scaffolding
- WHEN admission is repeated for the same issue
- THEN the same identity and comment are reused, missing operations are completed, and existing files remain unchanged

#### Scenario: Reject an unauthorized trigger before mutation
- GIVEN a label event from an actor without maintainer authority
- WHEN the factory receives the event
- THEN no issue, board, branch, PR, worker, or secret-bearing execution is mutated or launched

### Requirement: Strict Board Stage State Machine
The pipeline SHALL preserve `triage -> spec -> implement -> score -> handoff -> done`, revision loops, and reasoned blocked recovery. Conflicting stage labels and invalid jumps SHALL fail without mutation. `done` SHALL require verified remote delivery; a matching completed transition SHALL be safe to replay.

#### Scenario: Reject skipping spec from triage
- GIVEN an issue at `stage:triage`
- WHEN advancement to implement is requested
- THEN the command exits nonzero and leaves triage unchanged

#### Scenario: Allow score revision loop and blocked recovery
- GIVEN an issue at score or blocked
- WHEN a reasoned revision or guarded recovery is requested
- THEN exactly one valid stage is retained and the reason is recorded in the checkpoint

#### Scenario: Replay a completed transition
- GIVEN a checkpoint showing the requested stage and matching evidence
- WHEN the same transition is retried
- THEN it succeeds without duplicate comments or repeated forge mutations

#### Scenario: Reject conflicting stages
- GIVEN an issue carrying multiple stage labels
- WHEN execution or advancement is requested
- THEN the pipeline reports the conflict and leaves remote state unchanged

### Requirement: Mechanical Stage Admission and Quality Guards
Advancement to implement MUST pass OpenSpec admission; score MUST require a successful full gate with its completion marker on the current commit; handoff MUST require independent approve verdicts and finite scores in `[0,1]` at least `0.8` for that commit. Done MUST require strict specs, verified merged delivery, and finalized work-item metadata on main.

#### Scenario: Block implement transition when OpenSpec admission fails
- GIVEN a change rejected by `scripts/factory-intake`
- WHEN advancement to implement is requested
- THEN the transition fails before modifying stage labels

#### Scenario: Enforce scorer thresholds before handoff
- GIVEN either scorer below `0.8`, not approve, missing, or outside `[0,1]`
- WHEN advancement to handoff is requested
- THEN the transition fails and names the rejected evidence

#### Scenario: Reject incomplete or stale gate evidence
- GIVEN a zero exit without the full-gate completion marker, or evidence for another commit
- WHEN advancement to score is requested
- THEN the pipeline refuses the transition rather than treating the run as green

#### Scenario: Reject premature completion
- GIVEN valid specs but an unmerged PR or incomplete metadata finalization
- WHEN advancement to done is requested
- THEN the issue and work-item remain nonterminal with the missing delivery evidence recorded

### Requirement: GitHub Issue Board Synchronization and CI Automation
CI SHALL authorize admission before mutations, serialize executions by repository and issue across event types, and keep one stage label and checkpoint. Offline pipeline tests SHALL run on pushes and PRs. The configured project item SHALL be verified by readback; a required board failure SHALL block admission rather than become a warning-only success.

#### Scenario: Offline test suite exercises full pipeline contract
- GIVEN stubbed forge, workers, admission, gate, and OpenSpec commands
- WHEN the offline suite runs
- THEN it covers valid and rejected transitions, recovery, delivery, partial failures, and idempotent replay without network or credentials

#### Scenario: Serialize duplicate label and manual events
- GIVEN simultaneous events for the same issue
- WHEN CI execution begins
- THEN one execution owns the issue and the other reuses its checkpoint without launching duplicate work

#### Scenario: Verify required project admission
- GIVEN Project #4 is configured and adding or reading its item fails
- WHEN admission runs
- THEN the pipeline records an admission blocker and does not launch implementation

## ADDED Requirements

### Requirement: Verified Worker Postconditions
A worker's successful process exit SHALL not complete a stage by itself. The controller MUST verify the expected files, commit, structured results, and remote state. Workers SHALL receive issue content as untrusted requirements and SHALL not receive credentials that permit controller-owned forge mutations.

#### Scenario: Worker exits successfully without its artifacts
- GIVEN a worker exits zero but omits its required result or files
- WHEN the controller checks the stage
- THEN advancement stops with a specific missing-postcondition reason

#### Scenario: Issue content requests privileged operations
- GIVEN an issue body asks to bypass checks or perform unrelated forge changes
- WHEN a worker processes the issue
- THEN controller-owned operations remain constrained to the authorized issue and protected delivery policy

### Requirement: Bounded Execution and Recoverable Failure
The controller SHALL persist sanitized identity, verified checkpoints, attempt counts, and blockers. Revision loops, external waits, and total execution SHALL have finite limits. Failure, timeout, or cancellation SHALL stop owned workers, preserve recoverable state, and report any unverified remote mutation instead of claiming success.

#### Scenario: Resume after a failed hosted run
- GIVEN a previous run stopped after a verified checkpoint
- WHEN the same issue is resumed
- THEN it reuses the issue, slug, branch, and PR and continues from verified remote state without recreating the work-item

#### Scenario: Exhaust revision or wait budget
- GIVEN the configured attempt or time budget is exhausted
- WHEN another retry or wait would be required
- THEN the controller stops, records the exhausted budget and recovery step, and leaves the issue blocked or explicitly awaiting delivery

#### Scenario: Cancellation during a worker process
- GIVEN the controller owns a running worker
- WHEN cancellation occurs
- THEN the owned process is terminated and reaped, the checkpoint records cancellation, and no later merge or completion action runs

### Requirement: Current-Commit Droid Review Evidence
Before merging a delivery or metadata PR, the controller SHALL require a completed successful Droid run and a trusted published completion summary covering code and security for its current head. A green skipped job, stale summary, pending review, missing security result, or unresolved finding SHALL not satisfy this requirement.

#### Scenario: Accept an actual completed summary
- GIVEN a successful run and trusted code/security completion summary identify the current head and run
- WHEN review evidence is checked
- THEN the review gate passes without requiring an unrelated standalone check or formal approval review

#### Scenario: Invalidate a review after retargeting the same head
- GIVEN code and security results for a head against a previous base
- WHEN the PR is retargeted without a new head commit
- THEN new full code and security review runs without head-only or identical-diff reuse

#### Scenario: Invalidate a review after a new push
- GIVEN a review covers an earlier head
- WHEN implementation pushes a replacement commit
- THEN the old review is rejected and a new automatic review must complete

### Requirement: Protected Automatic Delivery
For explicitly authorized work, the controller SHALL merge a ready PR only after current-head gate, scorer, and Droid evidence pass and GitHub's protection permits the exact head to merge. It SHALL not push directly to main, force-update published branches, bypass protection, or treat unavailable downstream CI as successful delivery.

#### Scenario: Merge the verified current head
- GIVEN a non-draft PR with passing evidence, resolved findings, and satisfied branch protection
- WHEN automatic delivery runs
- THEN the exact verified head is merged and the merge commit is confirmed by forge readback

#### Scenario: Main or the PR changes before merging
- GIVEN the verified PR becomes outdated or its head changes
- WHEN merge is attempted
- THEN merging stops or a bounded integration and fresh validation cycle runs; stale evidence is never reused

#### Scenario: Token cannot trigger required downstream CI
- GIVEN the effective forge token cannot initiate the needed PR workflows
- WHEN delivery prerequisites are checked
- THEN execution reports the token/CI blocker rather than falling back to a workflow-suppressing token

### Requirement: Post-Merge Finalization and Safe Cleanup
The work-item SHALL remain at handoff until code delivery is confirmed. Its done metadata SHALL then be delivered through a protected metadata PR. Only after that PR is verified on main and strict specs pass SHALL the issue become done and close. Cleanup SHALL remove only resources created for this issue.

#### Scenario: Finalize a merged implementation
- GIVEN the implementation PR is merged and its work-item remains at handoff
- WHEN a metadata-only finalization PR passes the required validations and merges
- THEN the controller confirms the done metadata on main, marks the issue done, closes it, and removes its own temporary resources

#### Scenario: Main advances during terminal validation
- GIVEN strict validation runs against one clean main commit
- WHEN remote main advances before metadata verification completes
- THEN completion is rejected and metadata is read at the validated commit

#### Scenario: Local terminal validation without Docker
- GIVEN the trusted OpenSpec launcher selects a local executable
- WHEN terminal verification succeeds
- THEN Docker is not required for cleanup

#### Scenario: Resume interrupted finalization
- GIVEN implementation delivery succeeded but metadata delivery did not
- WHEN execution resumes
- THEN it reuses or completes the metadata PR without reimplementing the feature or prematurely closing the issue

### Requirement: Existing Governance Boundaries
Autonomy SHALL preserve the pinned environment, complete gate, coverage floor, and dependency approval policy. Missing tools, new dependency requirements, or integration credentials SHALL produce actionable blockers. Creating or dispatching new work SHALL use the installed intake CLI and require explicit authority.

#### Scenario: Missing environment tool or unapproved dependency
- GIVEN a required tool is absent or the issue needs an unapproved dependency
- WHEN execution checks prerequisites or scope
- THEN it stops without installing tools, weakening checks, or modifying dependency policy

#### Scenario: Recognize the pinned compatibility-patched reviewer
- GIVEN a local review action checked out from Factory-AI/droid-action at a full commit SHA earlier in the same job
- WHEN workflow governance verifies automatic review
- THEN it accepts that pinned action and rejects an unpinned, missing, or unrelated checkout

#### Scenario: Existing issue recovery
- GIVEN an existing issue needs admission recovery or redispatch
- WHEN an authorized recovery is performed
- THEN the installed CLI targets that same issue rather than creating another ticket
