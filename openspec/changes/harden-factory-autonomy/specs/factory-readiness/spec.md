## Purpose

Provide an evidence-based, non-mutating assessment of whether Crust's factory can execute and deliver explicitly authorized work without weakening repository governance.

## ADDED Requirements

### Requirement: Honest Non-Mutating Readiness Report
The readiness command SHALL report identified checks as passed, blocked, or not-run, with evidence and remediation. It SHALL exit zero only when all checks required for the selected mode pass. It SHALL not create tickets, change settings, launch workers, merge PRs, or invent a complete Factory readiness score.

#### Scenario: Report an unmet execution prerequisite
- GIVEN a required prerequisite is missing
- WHEN readiness is assessed
- THEN the report names the blocker and remediation, exits nonzero, and leaves local and remote configuration unchanged

#### Scenario: Distinguish unavailable evidence
- GIVEN an online check cannot run or lacks access
- WHEN readiness is assessed
- THEN that check is not-run or blocked rather than passed merely because a configuration reference exists

### Requirement: Local Execution Integrity
Offline readiness SHALL check required commands, the repository's preflight result, pinned container consistency, existing runner/worker/scorer/prompt references, and the supported runtime contract. Unsupported manifest forms SHALL be explicit blockers; the check SHALL not claim generic YAML schema compliance or change the declared Open Factory Spec version.

#### Scenario: Broken reference or mismatched image
- GIVEN a missing stage prompt or a runner digest inconsistent with the pinned environment
- WHEN offline readiness runs
- THEN it identifies the exact reference or pin and refuses execution readiness

#### Scenario: Candidate preflight cannot alter trusted state
- GIVEN an alternate checkout with unchecked preflight code
- WHEN readiness runs on the host
- THEN it uses an enforced container with disposable caches and reports, and removes its owned resources even on interruption
- AND a failed manifest or devcontainer bypass blocks preflight before execution

#### Scenario: Generic parser is unavailable
- GIVEN the image lacks a general YAML parser
- WHEN the supported manifest reference checks run
- THEN they use the documented bounded contract, reject unsupported syntax, and do not install a parser or claim full upstream schema validation

#### Scenario: SIGTERM cleans up standalone readiness resources
- GIVEN standalone readiness has started an owned preflight process and resources
- WHEN it receives SIGTERM
- THEN it performs bounded cancellation and removes only resources owned by that run before exiting

#### Scenario: Timed-out Droid version probe leaves no container
- GIVEN the configured Droid binary hangs during `--version`
- WHEN readiness times out or is cancelled
- THEN it terminates and removes the specifically named probe container within a bounded cleanup period

### Requirement: Protected Credential and Authority Checks
Online readiness SHALL verify the effective execution identity, repository write/PR access, required project admission, and downstream CI capability without exposing credential values. Secret-name existence SHALL not prove a valid Factory key. Missing access SHALL block the mode that requires it.

#### Scenario: Secret exists but key has not been tested
- GIVEN GitHub lists FACTORY_API_KEY but no authenticated model check has been authorized
- WHEN readiness runs
- THEN it reports secret presence separately from unverified key validity and does not launch a model request

#### Scenario: Effective token cannot operate the configured board
- GIVEN Project #4 is required but the effective token lacks its access
- WHEN online readiness checks admission
- THEN it reports the board permission blocker without adding an item or changing the board

### Requirement: Delivery Readiness Evidence
Online readiness SHALL inspect actual branch protection, relevant workflow enablement/triggers, forge token capabilities, and recent verifiable review evidence. It SHALL distinguish ready configuration from a successful end-to-end delivery and SHALL not require enabling GitHub's queued auto-merge setting when an exact-head protected immediate merge is supported.

#### Scenario: Auto-merge repository setting is disabled
- GIVEN queued auto-merge is disabled but protected immediate PR merging is permitted
- WHEN delivery prerequisites are checked
- THEN the report evaluates immediate protected delivery and does not change repository settings

#### Scenario: Review run is green but skipped
- GIVEN a review job succeeded without a current-head published code/security result
- WHEN review evidence is assessed
- THEN the report does not count it as an exercised automatic review

#### Scenario: Open reviewable PR has a completed review with open findings
- GIVEN an open non-draft same-repo pull request targeting `main` has a trusted, non-skipped current-head combined code and security review whose workflow run, `run.pull_requests` base provenance, `securityReviewedHead`, `securityReviewedBase`, security summary line, and schema-valid findings list all match, even while one or more findings remain `"open"`
- WHEN online readiness assesses `review-evidence`
- THEN `review-evidence` reports `passed` because the automatic review pipeline demonstrably executed for that PR, while malformed or inconsistent finding entries remain `blocked` and delivery still enforces `require_resolved=True` so no PR with open findings can merge

#### Scenario: No open reviewable PR targeting main exists for run-to-PR provenance
- GIVEN no open non-draft same-repo non-Dependabot pull request targeting `main` exists on a non-truncated open PR page (`< 10` open PRs) because GitHub clears `run.pull_requests` once pull requests merge or close
- WHEN online readiness assesses `review-evidence`
- THEN `review-evidence` is reported as `not-run` (`required: false`) rather than falsely reporting `passed` or weakening strict `completed_review` run-to-PR provenance, while open reviewable PRs targeting `main` without valid current-head review evidence or truncated open PR pages remain `blocked` and delivery still enforces strict `completed_review` on the open PR before merge

#### Scenario: Open reviewable PR review is stale only behind a review workflow update on main
- GIVEN a non-truncated open PR page (`< 10` open PRs) has no open reviewable pull request passing `completed_review` against `main`'s current `.github/workflows/droid-review.yml`, and an open reviewable pull request targeting `main` has a trusted, non-skipped current-head combined code and security review whose `.github/workflows/droid-review.yml` matches its `base_sha` (the PR did not edit the review workflow) while `main` is strictly `ahead` of `base_sha` with an updated `.github/workflows/droid-review.yml`
- WHEN online readiness assesses `review-evidence`
- THEN `review-evidence` is reported as `not-run` (`required: false`) rather than falsely reporting `passed` or deadlocking pipeline startup before the controller can refresh the PR onto `main`, while PRs that edit `.github/workflows/droid-review.yml`, diverge from `main`, fail/skip review, or appear on a truncated open PR page remain `blocked` and delivery still enforces strict current-`main` `completed_review` before merge

#### Scenario: Atomic destination bypass is missing or restricted
- GIVEN an active ruleset restricting a two-parent `refs/heads/main` ref update (such as `pull_request`, `required_linear_history`, or `required_status_checks`), an unpaginated/truncated rule set, or an effective classic `branchProtectionRule` denies the controller's direct ref update
- WHEN online delivery readiness runs
- THEN it reports the `atomic-merge-destination` check as blocked independently of queued auto-merge settings
- AND it reports passed only when real schema-valid remote evidence confirms the controller identity can update `refs/heads/main` under every active restriction

### Requirement: Explicit Authenticated Smoke Check
A Factory-key smoke request SHALL run only when explicitly requested, perform no tool or repository mutation, and report its result separately from delivery readiness. The report SHALL contain no key values, prompts containing secrets, issue body dumps, or raw credential-bearing logs.

#### Scenario: Opt-in key validation
- GIVEN a user explicitly authorizes the authenticated smoke check
- WHEN the read-only model request completes
- THEN its success or failure is recorded without exposing the key and without claiming that delivery has been validated

#### Scenario: Smoke fixture fails when either forge token is present
- GIVEN a real-container worker smoke fixture receives `GH_TOKEN` or `GITHUB_TOKEN`
- WHEN the credential-isolation assertions run
- THEN either token independently makes the fixture fail before successful worker output is written

### Requirement: Worker Inference Isolation Evidence
Readiness SHALL report `worker-inference-isolation` as passed only from verifiable topology evidence: a per-run broker with pinned-image PKI, a host-isolated internal network denying external and host-service egress, broker refusal of non-allowlisted hosts, and a disposable worker session token. Readiness SHALL verify this without a model request and SHALL block with remediation otherwise.

#### Scenario: Workers would receive the upstream key or unrestricted egress
- GIVEN the runner cannot enforce an internal worker network and allowlisted credential-injecting broker, or worker containers would receive the upstream key
- WHEN readiness runs
- THEN it reports `worker-inference-isolation` as blocked with remediation and does not launch a worker

#### Scenario: Brokered topology verifies without a model request
- GIVEN an internal per-run network and credential-injecting broker isolate the upstream key and reject non-allowlisted CONNECT targets
- WHEN readiness runs
- THEN it reports `worker-inference-isolation` as passed from container and network topology evidence without contacting the inference endpoint

### Requirement: Orphaned Factory Volume Hygiene
Offline readiness SHALL block `orphaned-volumes` on unused local per-run caches and remediate with exact displayed names. Owner-scoped launches SHALL keep a fetch-to-gate lease and forward termination signals to the active child before releasing it. `scripts/factory-volumes` SHALL exclude Swarm volumes, intersect `--owner` and volume selectors, remove selected unused local volumes without `--force`, report partial failures nonzero, stop its child on `SIGTERM`, and leave other volumes untouched.

#### Scenario: Interrupted run leftovers are reported
- GIVEN a run killed before its owned-resource cleanup left a local per-run factory cache volume no container references
- WHEN offline readiness runs with a validated manifest
- THEN it reports `orphaned-volumes` as blocked, names the leftover volumes, and remediates with the exact displayed volume names so later daemon changes cannot widen deletion

#### Scenario: Cleanup removes only selected unused local factory volumes
- GIVEN unused local per-run factory volumes from multiple owners, an in-use per-run factory volume, a Swarm cluster volume, and volumes outside the per-run naming pattern
- WHEN the explicit cleanup command runs with an owner or exact-volume selection
- THEN it removes only the selected unused local per-run volumes without `--force` and leaves every other owner, in-use, cluster, and unrecognized volume untouched

#### Scenario: Live run cache survives cleanup during the fetch-to-gate interval
- GIVEN an owner-scoped `scripts/in-container` invocation whose `fetch` container has exited before the offline `gate` container attaches
- WHEN `scripts/factory-volumes cleanup` runs during that interval
- THEN the owner-labeled fetch container reference keeps the per-run Cargo cache intact until the gate finishes

#### Scenario: Abandoned fetch lease is recovered explicitly by owner
- GIVEN a hard-killed owner-scoped run left an exited `crust-fetch-lease-<owner>-<pid>` container referencing its Cargo cache
- WHEN `scripts/factory-volumes cleanup --owner <owner> --release-abandoned-lease` runs
- THEN only that owner's exited fetch lease and now-unreferenced local cache are removed while other owners and running containers remain untouched

#### Scenario: Partial failure reports confirmed deletions and fails nonzero
- GIVEN a cleanup selection where one volume succeeds and another fails removal
- WHEN `scripts/factory-volumes cleanup` runs
- THEN it prints confirmed deletions, identifies the failed volume on stderr, and exits nonzero

#### Scenario: SIGTERM stops active cleanup without starting further removals
- GIVEN `scripts/factory-volumes cleanup` is running a removal against Docker
- WHEN it receives `SIGTERM`
- THEN it stops and reaps the active Docker child and exits without starting subsequent removals

#### Scenario: No leftovers remain
- GIVEN no unused local per-run factory cache volumes
- WHEN offline readiness runs
- THEN it reports `orphaned-volumes` as passed
