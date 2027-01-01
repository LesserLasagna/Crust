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
The controller SHALL persist sanitized identity, verified checkpoints, attempt counts, and blockers with finite limits on revisions, waits, and runtime. Scorer rejections and trusted current-head Droid review findings on open implementation PRs SHALL share the same bounded revision budget, keeping review threads read-only. Failure, timeout, or cancellation SHALL stop owned workers, preserve recoverable state, and report unverified remote mutations rather than claiming success.

#### Scenario: Resume after a failed hosted run
- GIVEN a previous run stopped after a verified checkpoint
- WHEN the same issue is resumed
- THEN it reuses the issue, slug, branch, and PR and continues from verified remote state without recreating the work-item

#### Scenario: Handoff resume routes scorer rejections through bounded revision
- GIVEN a resumed implementation at handoff, main refresh, or partial handoff recovery whose independent scorers return `RevisionNeeded`
- WHEN remaining revision budget allows another attempt
- THEN the controller persists the incremented revision count before launch, passes scorer findings to the implementation worker, verifies handoff archive and work-item invariants, commits, re-runs the full gate, pushes the verified head, and re-scores without launching workers for metadata-only PRs

#### Scenario: Implementation delivery routes trusted Droid review findings through bounded revision
- GIVEN an open implementation PR without formal `CHANGES_REQUESTED` whose trusted completed current-head `droid-review` reports actionable open findings, whose resolved threads without verified human `User` resolution contain no human participation or truncated history, and whose unresolved threads are exclusively bot-authored `droid-finding:v1` threads with no human replies matching open findings in the current-head review state
- WHEN remaining revision budget allows another attempt within the active wait deadline
- THEN the controller verifies actionable findings before charging budget, re-checks live PR state, deadline, and review evidence immediately before spawning the worker (binding any pre-push verified finding-ID fallback strictly to the exact pushed checkpoint head when review evidence is absent, and cancelling cleanly without charging budget if findings cleared), frames findings as untrusted data, verifies handoff invariants, commits, passes the full gate and scorers, pushes without mutating any thread, and awaits fresh exact-head CI and `droid-review` auto-resolve evidence before merging

#### Scenario: Unresolved review threads after clean review fail closed for manual resolution
- GIVEN an open implementation PR whose trusted completed current-head `droid-review` passes cleanly with zero open findings, while any review thread remains unresolved or any resolved thread without verified human `User` resolution contains a human reply or truncated comment history
- WHEN delivery evaluates merge readiness (including the final post-wait audit before merging)
- THEN the controller never calls `resolveReviewThread` or posts thread replies and fails closed requiring manual resolution

#### Scenario: Human-authored review threads and formal change requests fail closed before worker launch
- GIVEN an existing same-repository PR discovered on the owned branch before validating its `main` target — draft or ready, after `intake` on resumed `implement` stage, during `score` recovery, adoption, partial handoff recovery, repeated scorer retries, or after checkpoint publication before worker spawn — with a non-`main` target, formal `CHANGES_REQUESTED`, any human-participated unresolved thread, any blocking resolved thread without verified human `User` resolution (including threads resolved between list and detail reads), a review verification error, a closed original PR, external head drift, or any bot thread not open in a trusted current-head review state
- WHEN delivery evaluates the PR or prepares any implementation revision
- THEN the controller fails closed without launching a worker (and before consuming revision budget prior to checkpoint publication) and never mutates any review thread, while a draft PR targeting `main` with no blocking state, no review verification failure, and absent review evidence on its draft head MAY safely transition ready and wait within bounded external wait budget for fresh review evidence (routing `main` movement through bounded stale-base refresh before re-scoring or worker launch)

#### Scenario: Metadata PRs never enter Droid review revision
- GIVEN an open metadata-only PR with an unresolved review thread or open `droid-review` finding
- WHEN delivery evaluates review readiness
- THEN the controller fails closed without launching an implementation worker and without resolving any thread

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

#### Scenario: Accept resolved nested finding records and base-bound security receipts
- GIVEN a completed combined code and automatic security review whose state records `securityReviewedHead` for the current head, `securityReviewedBase` for the current target base SHA, and resolved nested finding objects using `finding.severity`
- WHEN `completed_review` validates the summary
- THEN the review passes while missing/legacy or conflicting `securityReviewedBase`, conflicting nested states, or mismatched/conflicting nested severities (`finding.severity` vs `finding.sev`) remain rejected

#### Scenario: Base-bound security cache reuse and fail-closed live base verification
- GIVEN a prior review state on a pull request
- WHEN automatic code/security review evaluates cache reuse (`hasExistingSecurityReview`) or incremental planning (`prepareReviewLifecycle`)
- THEN security reuse requires both `securityReviewedHead === head` and `securityReviewedBase === liveBase` from an unconditional live `pulls.get` lookup; missing/legacy or conflicting `securityReviewedBase`, failed live `pulls.get` lookups, and mid-run base drift (`pullRequest.baseSha !== run.base`) fail closed by withholding reuse and forcing a full combined review

#### Scenario: CI verifies the shared retarget patch against the pinned review action
- GIVEN `.github/workflows/droid-review.yml` pins `Factory-AI/droid-action` and applies `scripts/patch-droid-retarget`
- WHEN CI runs on a push or pull request without secrets
- THEN `verify-droid-retarget` checks out that exact pinned SHA, applies the same shared patch script (covering retarget invalidation, `securityReviewedHead`/`securityReviewedBase` persistence, and unconditional live `pulls.get` verification), runs `scripts/tests/check_droid_retarget.mjs`, adapts upstream positive-reuse fixtures via `scripts/tests/adapt_droid_upstream_tests.py`, and runs upstream Bun tests so pin or patch drift fails CI

#### Scenario: Invalidate a review after a new push
- GIVEN a review covers an earlier head
- WHEN implementation pushes a replacement commit
- THEN the old review is rejected and a new automatic review must complete

### Requirement: Verified Review Session Precedence
`completed_review_details` SHALL order authenticated review sessions by ISO UTC `run_started_at` (using `(run_id, attempt)` when timestamps are absent and failing closed on mixed dated/undated run IDs), verify attempt-scoped Droid steps before treating unobserved `completed/success` runs as pending, authenticate skipped completions so old runs do not stall skipped heads and skipped reruns cannot revive older clean verdicts, and fail closed on conflicting same-session payloads.

#### Scenario: Later rerun attempt of an older run ID supersedes an earlier run
- GIVEN a clean completed review for a higher run ID started earlier than a pending or failed rerun attempt of a lower run ID on the same head and base
- WHEN `completed_review_details` evaluates session precedence
- THEN the later chronological rerun supersedes the earlier run, raising `ReviewEvidencePending` while in progress or `ValueError` once failed

#### Scenario: Unobserved completed run requires succeeded Droid review steps before blocking as pending
- GIVEN an unobserved newer `completed/success` workflow run on the current head and base
- WHEN its attempt-scoped jobs show `Run Droid Auto Review` was skipped rather than completed with success
- THEN the run is not promoted to `ReviewEvidencePending`, whereas a run with both required Droid review steps succeeded raises `ReviewEvidencePending`

#### Scenario: Authenticated skipped completion prevents historical pending loops and blocks stale clean revival
- GIVEN an authenticated skipped completion marker on the current head and base
- WHEN its workflow run is still in progress, or it has terminated without prior current-head review alongside an older successful run, or it supersedes a prior clean or open current-head review
- THEN an in-progress skipped run raises `ReviewEvidencePending`, a terminal skipped-only head raises `ReviewEvidenceMissing` instead of `ReviewEvidencePending`, and a terminal skipped rerun after prior current-head review raises terminal `ValueError` without reviving the older clean verdict

#### Scenario: Conflicting payloads for the same run and attempt fail closed
- GIVEN two authenticated completion comments claim the same `(run_id, attempt)` with different state payloads or resolution statuses
- WHEN `completed_review_details` evaluates the session
- THEN verification fails closed with `ValueError` instead of accepting either verdict

### Requirement: Protected Automatic Delivery
For explicitly authorized work, the controller SHALL deliver a ready PR only after current-head gate, scorer, Droid review, resolved-thread, and required PR approval evidence pass for the exact head and `main` base, pushing a locally built merge commit without force to `refs/heads/main` via a verified controller bypass. It SHALL not force-push, bypass required checks, reviews, or approvals, touch other branches, or treat unavailable CI as success.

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

### Requirement: Isolated Host Validation and Bounded Worker Artifacts
Host-side validation SHALL treat candidate files as data, not executable Python imports. Before reading or parsing a worker-produced manifest, the controller SHALL validate its path, file type, and size against the artifact bound and SHALL parse the same bounded bytes that may be adopted. A work item SHALL contain exactly one issue identity and exactly one target-branch identity, both equal to the assigned values.

#### Scenario: Candidate modules cannot run during intake validation
- GIVEN a candidate checkout contains standard-library-shadowing modules such as `pathlib.py` or `subprocess.py`
- WHEN trusted host-side intake validation runs from that checkout
- THEN candidate modules are not imported and validation uses the trusted checker

#### Scenario: Oversized or unsafe manifest is rejected before parsing
- GIVEN a worker returns a missing, non-regular, out-of-scope, or over-limit Cargo manifest
- WHEN the controller validates its artifacts
- THEN it rejects the artifact before unbounded host reads or TOML parsing

#### Scenario: Conflicting work-item identities are rejected
- GIVEN a work item contains duplicate or conflicting issue or branch fields
- WHEN membership or delivery identity is checked
- THEN it is rejected unless exactly one field of each kind matches the assigned issue and branch

### Requirement: Immutable, Pinned Quality Evidence
Authoritative gate evidence SHALL run from an isolated snapshot of the verified commit, excluding uncommitted build inputs. Factory verification SHALL use the pinned image and coverage minimum of at least 90%, preserving stricter floors. Controller-triggered hooks SHALL write reports to a private controller-owned directory. Handoff SHALL require applicable feature-specific tests as well as the full gate.

#### Scenario: Hidden untracked files cannot affect a committed gate result
- GIVEN the checkout contains ignored or hidden untracked build inputs
- WHEN authoritative quality verification runs for HEAD
- THEN only the committed snapshot is mounted and evidence identifies that commit

#### Scenario: Environment overrides cannot weaken factory quality evidence
- GIVEN the caller supplies a lower coverage minimum or a different image override
- WHEN factory quality or readiness verifies the candidate
- THEN it uses the pinned image and a coverage floor of at least 90%, while ordinary developer gate overrides remain available outside this authoritative path

#### Scenario: Candidate hook code cannot overwrite controller reports
- GIVEN a controller-triggered hook runs candidate build or test code
- WHEN it emits gate reports
- THEN those reports are isolated from controller-owned checkpoints and artifacts

#### Scenario: Required feature-specific checks fail delivery
- GIVEN a changed factory-script feature requires the offline pipeline suite
- WHEN handoff validates quality evidence
- THEN a missing or failing exact-head feature-specific result blocks delivery even if the full gate passes

### Requirement: Durable Review and Recovery Evidence
Review SHALL reject open or malformed findings, accept historical entries only when explicitly resolved or dismissed, and require durable security completion for the exact head rather than summary prose. Checkpoints SHALL preserve transition reasons and enough verified completion evidence to resume pushed work without relaunching its worker. Workflow governance SHALL require the exact trusted local reviewer path.

#### Scenario: Historical resolved findings do not block a clean review
- GIVEN a completed review contains findings with explicit resolved or dismissed states
- WHEN the controller validates the current review
- THEN it accepts those entries but rejects open findings, missing states, or malformed entries

#### Scenario: Summary prose cannot substitute for security completion
- GIVEN a review summary says security found no issues but lacks durable security completion for the head
- WHEN handoff validates review evidence
- THEN the review is rejected

#### Scenario: Recovery re-verifies pushed work after interruption
- GIVEN a verified spec or implementation commit was pushed but its stage label was not updated
- WHEN the controller resumes
- THEN it re-verifies the pushed commit and completes the interrupted transition without launching the worker again

#### Scenario: Revision reason survives checkpoint publication
- GIVEN a scorer-driven transition records a reason for returning to implementation
- WHEN the controller publishes its structured checkpoint
- THEN the reason remains available in recoverable controller state

#### Scenario: Reviewer path must match exactly
- GIVEN workflow governance sees a sibling path that shares the trusted reviewer path's prefix
- WHEN the workflow is validated
- THEN the unrelated local action path is rejected

### Requirement: Race-Safe Delivery and Exact Metadata Recovery
Delivery SHALL handle main movement across waits, preparation, and stale-ref rejections via bounded refresh. It SHALL bind review evidence to `main` and `baseRefOid`, enforce required PR approvals, reject unsigned-incompatible signature rules, push a fast-forward merge commit to `refs/heads/main` pinning `verified_base`, and propagate cancellation or budget exhaustion during readback. Recovery and terminal checks SHALL share ownership checks and verify exact metadata bytes and mode.

#### Scenario: Main advances while review evidence is pending
- GIVEN required review or CI evidence is pending and main advances
- WHEN the delivery wait polls
- THEN it returns to bounded main refresh and requires fresh exact-head evidence instead of exhausting the stale wait

#### Scenario: PR target changes during merge preparation
- GIVEN a PR is retargeted after target verification but before the merge ref update
- WHEN the final readback shows the new target
- THEN it fails closed without requesting any ref update

#### Scenario: A retarget race cannot redirect the merge destination
- GIVEN current-head quality and review evidence pass and the final readback verified the main destination
- WHEN a concurrent retarget or head change happens before the merge commit reaches the remote
- THEN the locally built merge commit still contains exactly the verified head tree
- AND the non-force update touches only `refs/heads/main`, so no other branch is modified
- AND delivery stops with a reconciliation error when the PR merged readback stays unverified

#### Scenario: Required PR approvals block direct delivery even with controller bypass
- GIVEN a ruleset or classic branch protection rule requires human, Code Owner, or last-push PR approval and the controller holds an `ALWAYS` bypass
- WHEN automated checks and Droid review pass without the required approval
- THEN delivery refuses to update `refs/heads/main` and leaves `main` unchanged

#### Scenario: Review evidence for a non-main base cannot be reused after retargeting
- GIVEN a PR temporarily targets a non-`main` branch with valid review evidence for that base
- WHEN the PR returns to `main` before final readback without fresh `main`-based review evidence
- THEN delivery rejects the non-`main` evidence and does not update `refs/heads/main`

#### Scenario: Merge readiness requires a verified atomic destination guarantee
- GIVEN the online readiness assessment inspects one shared paginated snapshot of branch rules, active rulesets, and classic branch protection rules protecting main without requiring unused squash merge methods
- WHEN any active rule restricting a two-parent `refs/heads/main` ref update (such as `pull_request`, `required_linear_history`, `required_status_checks`, or `required_signatures`), a classic branch lock (`lockBranch`), classic commit-signature policy, or classic protection without matching `pushAllowances`/admin bypass denies or is incompatible with the controller identity
- THEN readiness reports the atomic-merge-destination check as blocked with remediation
- AND it reports passed only when real schema-valid remote evidence shows the identity may update `refs/heads/main`

#### Scenario: Separately merged PRs are recovered without automatic merging
- GIVEN automatic delivery is unavailable or a merge was separately authorized
- WHEN a later run finds the delivery PR already merged
- THEN it recovers only after verifying the exact head, main destination, and merge ancestry

#### Scenario: Terminal verification rejects ambiguous ownership
- GIVEN multiple or truncated PR results share the owned branch, including an unmarked open PR
- WHEN recovery or terminal verification runs
- THEN both paths reject the ambiguous result using the same ownership check

#### Scenario: Metadata recovery accepts only the authorized byte change
- GIVEN a metadata PR changes status plus trailing bytes or executable mode
- WHEN recovery validates the diff
- THEN it rejects the PR because bytes or mode differ beyond the authorized status update

### Requirement: Brokered Worker Inference
Before starting a worker, the controller SHALL start a per-run HTTPS CONNECT broker holding `FACTORY_API_KEY` with pinned-image PKI. Workers SHALL hold only a disposable session token, proxy variables, and public CA on a host-isolated internal network (`inhibit_ipv4=true`). The broker SHALL bind only to its internal interface, allow only allowlisted hosts, and authenticate requests before dialing upstream. Cleanup SHALL remove owned containers and networks.

#### Scenario: Worker holds no upstream key
- GIVEN a tool-capable worker started by the controller
- WHEN the worker container runs
- THEN its environment and mounted files contain no upstream inference key and carry only the per-run session token, proxy address, and public CA certificate

#### Scenario: Worker egress is limited to the broker and allowlisted Factory hosts
- GIVEN a tool-capable worker started by the controller
- WHEN any direct connection beyond the per-run internal network or any broker CONNECT to a non-allowlisted host is attempted
- THEN the network or broker refuses it without exposing the upstream key

#### Scenario: Broker startup failure fails closed
- GIVEN the per-run broker cannot start or fails its topology verification
- WHEN a worker stage would run
- THEN the controller blocks the stage and never falls back to passing the upstream key to a worker

#### Scenario: Run cleanup removes the broker
- GIVEN an authorized run ends, times out, or is cancelled
- WHEN the controller cleans up
- THEN it removes the broker container and the per-run internal network it owns
