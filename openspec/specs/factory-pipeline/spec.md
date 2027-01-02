# factory-pipeline Specification

## Purpose

Defines Crust's label-triggered feature pipeline (`feature-pipeline`), its strict factory board state machine, mechanical stage admission/quality guards, and GitHub issue/CI synchronization.

## Surface Parity

- internal-only: configures repository CI workflows, board automation CLI (`scripts/feature-pipeline`), and OpenSpec parity validators rather than an end-user canvas operation in `crust-app` or `crust-cli`.

## Requirements

### Requirement: Feature Pipeline Label Trigger and Board Initialization
`scripts/feature-pipeline start` SHALL activate any GitHub issue carrying the `feature-pipeline` trigger label (applying it if `--apply-label` is set), assign `stage:triage` when no `stage:*` label exists, scaffold a local `factory/work-items/WI-*.md` entry and OpenSpec change slug when requested, and post a terse board checklist comment.

#### Scenario: Initialize pipeline on labeled issue
- GIVEN an open GitHub issue `#10` without any `stage:*` label
- WHEN `scripts/feature-pipeline start 10 --slug my-feature --apply-label` runs
- THEN `feature-pipeline` and `stage:triage` labels are applied to `#10`, a board checklist comment is posted without AI attribution, and local work-item/change scaffolding can be created cleanly

### Requirement: Strict Board Stage State Machine
`scripts/feature-pipeline advance` SHALL enforce the Crust factory board progression `triage -> spec -> implement -> score -> handoff -> done`, allowing `score -> implement` revision loops and transitions to or from `blocked` with an explicit `--reason`, while rejecting invalid stage jumps with a non-zero exit code.

#### Scenario: Reject skipping spec from triage
- GIVEN an issue currently at `stage:triage`
- WHEN `scripts/feature-pipeline advance 10 --to implement` is invoked
- THEN the command exits non-zero and leaves the `stage:triage` label unchanged

#### Scenario: Allow score revision loop and blocked recovery
- GIVEN an issue currently at `stage:score`
- WHEN `scripts/feature-pipeline advance 10 --to implement --reason "reviewer requested fixes"` runs, or transitions to `stage:blocked --reason "..."` and back to `stage:implement`
- THEN the `stage:*` labels transition atomically and the reason is recorded on the issue board comment

### Requirement: Mechanical Stage Admission and Quality Guards
`scripts/feature-pipeline` SHALL block stage advancement unless each stage's mechanical check passes: `spec -> implement` MUST pass `scripts/factory-intake <slug>`, `implement -> score` MUST pass the configured gate command, `score -> handoff` MUST record `code-quality >= 0.8` and `spec-conformance >= 0.8`, and `handoff -> done` MUST pass strict OpenSpec validation.

#### Scenario: Block implement transition when OpenSpec admission fails
- GIVEN an issue at `stage:spec` whose OpenSpec change fails `scripts/factory-intake`
- WHEN `scripts/feature-pipeline advance 10 --to implement --slug bad-change` is called
- THEN `factory-intake` failure aborts the transition before modifying any GitHub labels

#### Scenario: Enforce scorer thresholds before handoff
- GIVEN an issue at `stage:score` with `--code-score 0.5 --spec-score 1.0`
- WHEN `scripts/feature-pipeline advance 10 --to handoff` is called
- THEN the transition fails non-zero because both scores must be at least `0.8`

### Requirement: GitHub Issue Board Synchronization and CI Automation
`scripts/feature-pipeline` SHALL keep `stage:*` labels mutually exclusive on an issue (`sync-labels` idempotently provisions all labels), and `.github/workflows/feature-pipeline.yml` SHALL initialize `stage:triage` on `issues: [labeled]` events for `feature-pipeline` while running `scripts/test-feature-pipeline` on pushes and pull requests.

#### Scenario: Offline test suite exercises full pipeline contract
- GIVEN stubbed `gh`, `factory-intake`, `just gate`, and `openspec` binaries injected via environment variables
- WHEN `scripts/test-feature-pipeline` executes
- THEN it verifies `sync-labels`, `start`, `status`, every valid stage transition, rejected jumps, guard failures, loop-back, and `blocked` recovery with exit code `0`

### Requirement: Repository Issue Label Taxonomy Policy
Every issue in `LesserLasagna/Crust` SHALL carry exactly one `type:*` label (`type: feature`, `type: bug`, `type: chore`, `type: docs`, `type: incident`), at least one `area:*` label (`area: core`, `area: io`, `area: ui`, `area: ci`, `area: deps`, `area: telemetry`), and either one priority label (`P0`, `P1`, `P2`, `P3`) or `needs-triage`.

#### Scenario: Audit accepts compliant labeled issues
- GIVEN an issue carrying `type: feature`, `area: ui`, and either `P2` or `needs-triage`
- WHEN `scripts/feature-pipeline audit-labels <issue>` executes
- THEN the command exits `0` and reports the issue as compliant

#### Scenario: Audit rejects missing or duplicate taxonomy labels
- GIVEN an issue missing `type:*`, carrying duplicate `type:*` labels, missing `area:*`, or missing both `P0`-`P3` and `needs-triage`
- WHEN `scripts/feature-pipeline audit-labels` inspects that issue or `--all`
- THEN it prints the exact per-issue label violations to stderr and exits `1`

#### Scenario: CI workflow enforces label taxonomy on issue events
- GIVEN an issue opened, labeled, or unlabeled on GitHub
- WHEN `.github/workflows/feature-pipeline.yml` runs the `label-policy` job
- THEN `scripts/feature-pipeline audit-labels <issue>` validates the issue's taxonomy automatically

### Requirement: Project Board Auto-Add Workflow Audit
`scripts/feature-pipeline audit-project` SHALL read the built-in workflows of the Crust project (default `LesserLasagna` Project `#4`) and exit `0` only when `Auto-add to project`, `Item added to project`, `Item closed`, and `Pull request merged` are all enabled; it MUST exit `1` naming each disabled or missing workflow, and exit `2` when the project cannot be read.

#### Scenario: All required workflows enabled
- GIVEN Project `#4` with `Auto-add to project`, `Item added to project`, `Item closed`, and `Pull request merged` enabled
- WHEN `scripts/feature-pipeline audit-project` runs
- THEN it queries the `LesserLasagna` project number `4`, prints `audit-project: OK`, and exits `0`

#### Scenario: Required workflow disabled or missing
- GIVEN Project `#4` where `Auto-add to project` is disabled or `Pull request merged` is absent
- WHEN `scripts/feature-pipeline audit-project` runs
- THEN it prints an `audit-project: FAIL` line naming each such workflow to stderr and exits `1`

#### Scenario: Project not readable
- GIVEN a token that cannot read Project `#4`, or a non-numeric `--project` value
- WHEN `scripts/feature-pipeline audit-project` runs
- THEN it exits `2` with an error naming the problem

### Requirement: Project Board Settings Runbook
`docs/runbooks/operations.md` SHALL document the Project `#4` settings that put every new issue and pull request on the board: auto-add filter `repo:LesserLasagna/Crust is:issue,pr`, `Item added to project` setting Status to `Todo`, `Item closed` and `Pull request merged` setting Status to `Done`, and a test-issue check for what the API cannot read.

#### Scenario: Maintainer applies and verifies the settings
- GIVEN a maintainer with admin access to Project `#4`
- WHEN they follow the runbook and open a test issue in `LesserLasagna/Crust`
- THEN the issue appears in the `Todo` column without manual action, `just audit-project` exits `0`, and closing the issue moves it to `Done`

### Requirement: Spec-First Pull Request Enforcement
`scripts/check-spec-first pr-diff` SHALL require every pull request altering `crates/crust-core/src/`, `crates/crust-app/src/`, `crust-cli`, `crust-mcp`, `openapi/crust-api.yaml`, or factory scripts to update an OpenSpec spec or delta, enforced in `.github/workflows/openspec.yml`.

#### Scenario: Pull request modifies governed code without a spec update
- GIVEN a pull request diff modifying `crates/crust-app/src/app.rs` with no matching update under `openspec/`
- WHEN `scripts/check-spec-first pr-diff` inspects the diff
- THEN the command names the un-specced files on stderr and exits `1`

#### Scenario: Pull request updates a spec alongside governed code
- GIVEN a pull request diff modifying `crates/crust-app/src/app.rs` and `openspec/specs/paint-ui/spec.md` (or an active change delta)
- WHEN `scripts/check-spec-first pr-diff` runs
- THEN the spec-first diff check and cross-spec check pass with exit code `0`

### Requirement: Cross-Spec Consistency and Conflict Check
`scripts/check-spec-first cross-specs` and `scripts/factory-intake` SHALL cross-check all `openspec/specs/*/spec.md` files and active change deltas, rejecting duplicate requirement titles, dangling `MODIFIED`/`REMOVED` targets, oversized (>500 char) requirements, and changes missing `## Cross-Spec Impact`.

#### Scenario: Duplicate requirement or missing Cross-Spec Impact fails validation
- GIVEN two capability specs defining the same `### Requirement:` title or an active change proposal lacking `## Cross-Spec Impact`
- WHEN `scripts/check-spec-first cross-specs` (or `scripts/factory-intake`) executes
- THEN it reports the exact conflict or missing section on stderr and exits `1`

#### Scenario: Valid delta spec compatible with existing specs passes
- GIVEN a change under `openspec/changes/<slug>/` with `## Cross-Spec Impact` and valid `ADDED`/`MODIFIED` deltas targeting existing capability requirements
- WHEN `scripts/check-spec-first cross-specs --change <slug>` runs
- THEN it verifies all deltas against existing `openspec/specs/*/spec.md` and exits `0`

### Requirement: Tri-Surface Feature Parity Enforcement
Active OpenSpec changes SHALL define valid `## Surface Parity` covering Desktop GUI (`crust-app`), WebAssembly (`wasm32`), and CLI/OpenAPI/MCP (`crust-cli`/`crust-api`/`crust-mcp`)—or a justified `gui-only:`/`web-only:`/`desktop-only:`/`cli-only:`/`api-only:`/`mcp-only:`/`internal-only:` exception. Direct living-spec edits keep legacy two-surface compatibility until migrated.

#### Scenario: Active change omitting Surface Parity fails validation
- GIVEN an active OpenSpec change under `openspec/changes/<slug>/` lacking a valid tri-surface or justified `## Surface Parity` section
- WHEN `scripts/check-spec-first cross-specs --change <slug>` or `scripts/factory-intake <slug>` runs
- THEN validation reports the missing or incomplete `## Surface Parity` section on stderr and exits `1`

#### Scenario: CLI, MCP, or OpenAPI code change or direct living-spec edit without parity fails pr-diff
- GIVEN a pull request altering `crust-cli`, `crust-mcp`, or `openapi/crust-api.yaml` without a surviving spec update, or modifying a living `spec.md` without `## Surface Parity`
- WHEN `scripts/check-spec-first pr-diff` inspects the diff
- THEN the check names the ungoverned or incomplete files on stderr and exits `1`

### Requirement: Ordered Core+CLI-First Delivery Progression
Behavioral work items SHALL follow the 7-step order by default: Spec-first, Core+CLI TDD (`crust-core`/`crust-cli`/`openapi`/`crust-mcp`), Desktop TDD (`egui_kittest`), WebAssembly TDD/build (`PaintAppState`, `scripts/build-wasm`, `scripts/test-deploy-web`), E2E and `just gate`, Docs, and Auto-Wiki (`scripts/build-wiki`), skipping only surfaces with justified `## Surface Parity` exceptions.

#### Scenario: Work item follows ordered Core+CLI-first steps
- GIVEN a behavioral work item touching shared canvas or document logic
- WHEN it progresses through `triage`, `spec`, `implement`, `score`, and `handoff`
- THEN `tasks.md` and implementation verify Core+CLI TDD before Desktop and WebAssembly, run E2E/`just gate`, update docs, and verify `scripts/build-wiki` + `scripts/test-build-wiki`

### Requirement: Non-Fatal Quota Pause and Main Branch Signal Hygiene
`scripts/run-droid-pipeline` SHALL classify Droid HTTP `402`/`429` quota errors, move the issue to `stage:blocked` with any reset hint, emit `::warning::`, and exit `75` (or `0` when `FACTORY_NONFATAL_QUOTA=1`, preserving exit `1` for crashes). `.github/workflows/feature-pipeline.yml` SHALL set `FACTORY_NONFATAL_QUOTA=1` and log `issues`-event `label-policy` violations via warnings and `$GITHUB_STEP_SUMMARY` without marking `main` red.

#### Scenario: Droid HTTP 402 or 429 quota exhaustion pauses cleanly without failing main CI
- GIVEN `scripts/run-droid-pipeline` invoking `droid` on issue `#87` when Droid fails with HTTP `402` (`resets in 2h 18min`) or `429`
- WHEN `FACTORY_NONFATAL_QUOTA=0` vs `FACTORY_NONFATAL_QUOTA=1`
- THEN the issue receives `stage:blocked` with the reset hint, `::warning::` and `$GITHUB_STEP_SUMMARY` are emitted, default mode exits `75`, and `FACTORY_NONFATAL_QUOTA=1` exits `0`

#### Scenario: Non-quota runner crash preserves exit 1 and label-policy warns cleanly on main
- GIVEN a generic non-quota Droid crash (`exit 1`) or an `issues`-event `label-policy` mismatch
- WHEN `scripts/run-droid-pipeline` or `label-policy` runs in CI
- THEN a genuine non-quota crash still advances to `stage:blocked` and exits `1`, while `issues`-event `label-policy` reports exact violations via `::warning::` and `$GITHUB_STEP_SUMMARY` without triggering false `main` failure alerts

### Requirement: Trusted Issue Author Verification
`feature-pipeline.yml` `board-intake` and `scripts/factorylib/controller.py` SHALL require the target issue's `author_association` to be `OWNER`, `MEMBER`, or `COLLABORATOR` before admission or reading title/body. The controller MUST also confirm `admin`, `maintain`, or `write` permission. Outsider associations skip intake (`authorized=false`) and are refused by the controller; API errors or unexpected values fail closed.

#### Scenario: Untrusted issue author is refused before admission or reading body
- GIVEN an open issue whose `author_association` is `NONE`, `FIRST_TIME_CONTRIBUTOR`, `FIRST_TIMER`, `CONTRIBUTOR`, or `MANNEQUIN`
- WHEN `board-intake` or `Controller.stage()` / `Controller.prepare()` evaluates the issue
- THEN `board-intake` emits `authorized=false` without invoking `droid-pipeline`, and the controller raises a refusal error before fetching issue title or body

#### Scenario: API error or unexpected association fails closed
- GIVEN an issue lookup that fails, returns a non-issue or pull request, omits `author_association`, or returns an unrecognized association value
- WHEN `board-intake` or `Controller.stage()` evaluates the issue
- THEN admission fails closed with a non-zero exit or raised error without reading untrusted title/body or mutating repository state

#### Scenario: Trusted repository insider with write access is admitted
- GIVEN an open issue whose `author_association` is `OWNER`, `MEMBER`, or `COLLABORATOR` and (in the controller) whose author holds `admin`, `maintain`, or `write` permission
- WHEN `board-intake` and `Controller.stage()` evaluate the issue
- THEN `board-intake` sets `authorized=true` and the controller proceeds to read issue state and title/body

### Requirement: Factory Operations Cache Hygiene and Board Audit Documentation
`docs/automation.md` SHALL include a `Cache volume hygiene and board audits` subsection under `## Prerequisites` documenting `scripts/factory-volumes list` and `scripts/factory-volumes cleanup` (referencing the `orphaned-volumes` offline readiness check), along with `scripts/feature-pipeline audit-project` and `scripts/feature-pipeline audit-labels --all --state all`, using exact repository paths that pass `cargo xtask check`.

#### Scenario: Operator locates cache volume hygiene commands under Prerequisites
- GIVEN a maintainer reading `## Prerequisites` in `docs/automation.md` after an `orphaned-volumes` offline readiness finding
- WHEN they inspect the `Cache volume hygiene and board audits` subsection
- THEN it documents `scripts/factory-volumes list` and `scripts/factory-volumes cleanup` and references the `orphaned-volumes` offline readiness check using exact existing repository paths

#### Scenario: Operator locates Project #4 and label taxonomy audit commands
- GIVEN a maintainer verifying Project #4 built-in workflows and repository issue label taxonomy from `docs/automation.md`
- WHEN they inspect the `Cache volume hygiene and board audits` subsection under `## Prerequisites`
- THEN it documents `scripts/feature-pipeline audit-project` and `scripts/feature-pipeline audit-labels --all --state all`

#### Scenario: Documentation and repository quality checks pass
- GIVEN the updated `docs/automation.md` file
- WHEN `cargo xtask check`, `typos`, `editorconfig-checker`, and `scripts/in-container just gate` run
- THEN every referenced repository path, relative link, and command passes with zero findings and the full gate prints `gate: PASSED, every step ran`

### Requirement: Automated In Review Pull Request Processing
`scripts/process-in-review` (`feature-pipeline process-in-review`, `just process-in-review`) SHALL discover same-repo `In Review` PRs (incl. `MERGED` recovery) on Project `#4` (fail-closed on truncation), verify maintainer access, run optional Opus `/lean-review`, defer `crust-factory-delivery:v1` PRs, re-check CI/provenance/comments/TOCTOU before `--match-head-commit` squash-merge, sync `Done` with readback, and prune marked worktrees and orphaned Docker volumes.

#### Scenario: Clean In Review PR is merged, synced to Done, and cleaned up
- GIVEN an open non-draft PR targeting `main` in Project `#4` `In Review` without a `crust-factory-delivery:v1` marker, with green required CI, completed Droid or Claude fallback review, `check-pr-comments` passing (plus `--require-lean-review` when set), zero unresolved threads, and clean mergeability
- WHEN `scripts/process-in-review --all` runs under a maintainer actor
- THEN it re-checks live PR state, runs `gh pr merge --squash --delete-branch --match-head-commit <head>`, updates Project `#4` `Status = Done` on both the PR and linked closing issue(s) with readback verification, and prunes owned temp worktrees and unused local per-run Docker cache volumes

#### Scenario: Factory-delivery PR is not prematurely squash-merged
- GIVEN an open `In Review` PR whose body carries `<!-- crust-factory-delivery:v1 issue=<N> kind=implementation -->`
- WHEN `scripts/process-in-review` inspects the PR
- THEN it returns `delegated_factory` without calling `gh pr merge` so the two-PR `delivery.py` contract remains intact

#### Scenario: Truncated project readback or non-maintainer actor fails closed
- GIVEN a Project `#4` query where `hasNextPage` is true or `totalCount > len(items)`, or an acting user lacking `admin`/`maintain`/`write` repository permission
- WHEN `scripts/process-in-review` runs without `--dry-run`
- THEN it fails closed with a non-zero exit code without commenting, merging, or mutating Project `#4`

### Requirement: Dependabot Review Trigger and Conflict Rebase Automation
For PRs strictly authored by `dependabot[bot]` (verified Bot identity), `scripts/process-in-review` SHALL post an authenticated idempotent `@droid review` comment once required CI checks pass on the current head (never via `pull_request_target`) and a bounded idempotent `@dependabot rebase` comment on `CONFLICTING`/`DIRTY` PRs; for non-Dependabot conflicts it SHALL post an idempotent conflict notice without force-pushing.

#### Scenario: Dependabot PR with green CI triggers Droid review once per head
- GIVEN an open PR authored by a verified `Bot` login `dependabot[bot]` with green required CI on `headRefOid` and no completed/pending Droid review, clean Claude fallback, or prior `crust-dependabot-review:v1` marker for that head
- WHEN `scripts/process-in-review` runs
- THEN it posts a comment headed by `<!-- crust-dependabot-review:v1 head=<head> -->` containing `@droid review`, and re-running on the same head waits without posting a duplicate

#### Scenario: Conflicting Dependabot and non-Dependabot PRs are handled safely
- GIVEN an open PR with `mergeable == "CONFLICTING"` or `mergeStateStatus == "DIRTY"`
- WHEN `scripts/process-in-review` runs
- THEN a verified `dependabot[bot]` PR receives at most one `<!-- crust-dependabot-rebase:v1 head=<head> base=<base> -->` `@dependabot rebase` comment per pair (capped at 3), while a non-Dependabot PR receives an idempotent `<!-- crust-in-review-conflict:v1 head=<head> base=<base> -->` notice with no force-push

### Requirement: Unified PR Head Admissibility and Review Gate
`scripts/factorylib/review_gate.py` SHALL own PR head admissibility, live review-state re-reads, and merge-time checks across `delivery.py`, `controller.py`, and `readiness.py`, coordinating promotion waits and stale-base refresh callbacks with `delivery.py`. Callers MUST pass a `GateIntent` and receive an `AdmissibilityResult` carrying any admitted stale base, admitting pre-push bot threads across pending reviews while failing closed on maintainer vetoes.

#### Scenario: Post-push pending review with pre-push verified bot threads is admitted
- GIVEN a checkpoint push under `GateIntent.VERIFY_POST_PUSH` with `pre_push_verified_bot_ids` whose head triggers a queued/in-progress Droid review run or active review marker
- WHEN `ReviewGate.check_admissibility` re-reads live PR state and receives `ReviewEvidencePending` (either directly or after `ReviewEvidenceMissing`)
- THEN it admits `refreshed_ids <= pre_push_verified_bot_ids` while still failing closed on any `CHANGES_REQUESTED`, blocking human thread, head drift, or unverified new bot thread

#### Scenario: Stale-base admission is returned explicitly on PR adoption
- GIVEN an open ready PR whose bot threads belong to a verified stale-base review whose base is a trusted ancestor of `main`
- WHEN `ReviewGate.check_admissibility(GateIntent.ADOPT_EXISTING_PR, ...)` runs
- THEN it returns `AdmissibilityResult(verified_bot_ids=..., admitted_stale_base=<old_base>)` directly with no hidden mutable attribute on `Delivery`

#### Scenario: Pre-worker and pre-merge checks re-read live PR review state after slow lookups
- GIVEN an open PR undergoing review-evidence verification before worker launch or merge
- WHEN a maintainer veto (`CHANGES_REQUESTED` or blocking human thread) or unaddressed Claude lean-review finding arrives during Actions lookups
- THEN the post-lookup live snapshot re-read detects it and fails closed before launching a worker or merging

#### Scenario: Readiness review scan delegates through review_gate
- GIVEN open reviewable PRs scanned during readiness verification
- WHEN `find_readiness_review_evidence` runs
- THEN it uses bounded comment readback (`fetch_issue_comments`), `REVIEW_WORKFLOW_PATH`, and `--jq "{status: .status}"` on `/compare/` to classify `passed`, `stale-workflow`, or `missing`

### Requirement: Head-Bound Revision Feedback Persistence and Rollback
Before advancing to `implement` for scorer revision, `controller.py` SHALL persist bounded `revision_findings` (`{"head": <sha>, "items": [...]}`, validated by `evidence.py`: ≤100 items, ≤2,048 chars each, 16,000-byte JSON cap, no control chars). Recovery SHALL replay them only on the matching head; a pushed descendant at `implement` clears them and transitions to `score`. On post-`advance` veto, roll back to `score` (`push=False`) first, preserving feedback and surfacing rollback errors.

#### Scenario: Cancelled revision resumes with bounded scorer feedback
- GIVEN scorers raise `RevisionNeeded` with up to 100+ maximum-length findings and execution is cancelled after `advance("implement")`
- WHEN the controller resumes at `implement` on the same head
- THEN checkpoint validation succeeds and the revision worker receives the persisted bounded findings

#### Scenario: Descendant push clears stale findings and reverifies at score
- GIVEN a recovered `implement` checkpoint carries `revision_findings` bound to an ancestor head while `origin/<branch>` already points to a strict descendant head
- WHEN `Controller.prepare` and `Controller.resume_transition` run
- THEN stale `revision_findings` are cleared and the controller re-runs the quality gate and advances to `score` instead of replaying old findings

#### Scenario: Failed rollback preserves feedback and surfaces both errors
- GIVEN a post-`advance("implement")` admissibility check raises a review veto and the subsequent `advance("score", ..., push=False)` rollback fails
- WHEN the controller handles the rollback failure
- THEN `revision_findings` remain intact and the raised error reports both the original veto and the unverified remote stage rollback
