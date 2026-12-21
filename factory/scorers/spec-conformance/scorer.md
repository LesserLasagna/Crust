---
name: Spec Conformance
description: Evaluates whether the implementation satisfies the technical spec and work-item acceptance criteria.
stages:
  - score
labels:
  - value: approve
    score: 1.0
    description: Every requirement, edge case, and test expectation in the spec is satisfied and verified.
  - value: revise
    score: 0.5
    description: Main happy path works, but an edge case, keyboard shortcut, or spec invariant is missing or untested.
  - value: block
    score: 0.0
    description: Diverges from the spec, omits required features, or tests are mocked/skipped.
passingScore: 0.8
samplingRate: 100
---

# Rubric

Evaluate the feature branch against `openspec/specs/`, `openspec/changes/`,
`docs/specs/`, and `factory/work-items/`:
1. Spec-first & cross-spec check: the change updated specs before implementation, includes `## Cross-Spec Impact` and Tri-Surface `## Surface Parity` (Desktop GUI, WebAssembly, CLI/OpenAPI/MCP — or rejects lazy/unjustified `gui-only:`/`web-only:`/`desktop-only:`/`cli-only:`/`api-only:`/`mcp-only:`/`internal-only:` claims), `scripts/check-spec-first cross-specs` passes with zero cross-capability conflicts, and every requirement passes `openspec validate --strict`.
2. Every public API, tool, CLI command, OpenAPI route, MCP tool/resource, Desktop GUI control, and WebAssembly behavior follows the 7-step Core+CLI-first order as specified in the OpenSpec scenarios and work item, with docs and auto-wiki (`scripts/build-wiki`) updated when applicable.
3. Edge cases (bounds, empty/zero-area shapes, flood-fill termination, undo/redo
   truncation, corrupt PNG errors) have explicit passing unit tests.
4. No features outside the minimal Paint feature set were bolted on unrequested.

Read the assigned `base..head` diff and exact-head gate record from
`<checkout>/.factory/context.json`. Return only this scorer's structured result and leave
repository files unchanged.
