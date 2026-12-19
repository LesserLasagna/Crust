## Why

Crust has a working label pipeline and Droid reviews, but its manifest promises delivery to main while its runtime stops at a Draft PR. Reliable autonomy needs executable postconditions, resumable state, and verified delivery rather than one successful agent exit.

## What Changes

- Add a non-mutating readiness check for local tools, manifest references, container pins, credentials, board admission, and protected-branch delivery prerequisites, with explicit passed, blocked, and not-run results.
- Replace the monolithic agent prompt as the authority for stage completion with a bounded controller that invokes stage workers and verifies their outputs.
- Preserve explicit maintainer-authorized issue admission, OpenSpec admission, the complete gate, both scorer thresholds, and repository protection.
- Bind gate evidence, independent scorer results, and the published Droid code/security review to the current PR head.
- Keep host-side validation isolated from candidate imports and artifacts, and bind authoritative gate evidence to a committed snapshot and pinned policy.
- Reuse the same issue, work-item, branch, and PR on repeated events and recovery; serialize per issue and bound revision, waiting, and cancellation.
- Preserve verified transition state across interruption and fail closed on delivery races, ambiguous PR ownership, or metadata changes beyond the authorized status edit.
- Open a non-draft delivery PR, merge it only after verified checks and review, then finalize work-item metadata through a protected metadata PR before closing the issue.
- **BREAKING:** `handoff -> done` will require verified remote delivery and finalized work-item metadata, not strict OpenSpec validation alone. Existing CLI entry points and other stage transitions remain available.
- Align `factory/factory.yaml`, stage and worker contracts, the GitHub workflow, and the runtime documentation with controlled automatic delivery.

## Capabilities

### New Capabilities

- `factory-readiness`: Non-mutating, evidence-based readiness assessment and explicit execution prerequisites for the Crust factory.

### Modified Capabilities

- `factory-pipeline`: Authorized admission, idempotent recovery, bounded execution, commit-bound quality evidence, controlled PR merging, and truthful terminal state.

## Impact

- Runtime and tests: `scripts/run-droid-pipeline`, `scripts/feature-pipeline`, `scripts/factory-intake`, `.githooks/`, `crates/xtask`, `scripts/test-feature-pipeline`, and focused controller/readiness tests.
- Configuration and documentation: `factory/`, `.github/workflows/feature-pipeline.yml`, `.github/workflows/droid-review.yml`, and relevant command documentation.
- Neither `crust-core` nor `crust-app` needs application changes. No Cargo dependency, `Cargo.lock`, `deny.toml`, license policy, or coverage-floor change is proposed.
- Use existing Bash, Python standard-library, jq, Git, GitHub CLI, OpenSpec, and pinned-container tools. No installation repairs, generic YAML parser dependency, or Open Factory Spec version migration.
- Out of scope: Paint features, spontaneous backlog selection, new account integrations, telemetry services, published-history rewrites, permission bypasses, automatic dependency approval, and claims of a complete 84-criterion readiness evaluation.
- This change contains planning artifacts only. Implementation and live acceptance runs follow a separate apply request.

## Cross-Spec Impact

This change refines factory-pipeline admission, review and delivery while preserving
its spec-first and cross-spec checks. It adds factory-readiness without changing
paint-ui, canvas, image I/O, telemetry or development-loop capabilities.

## Surface Parity

internal-only: This change covers factory controller, readiness, hook, and
workflow governance. It adds no Desktop GUI, CLI, OpenAPI, or MCP behavior.
