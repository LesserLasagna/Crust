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
1. Every public API, tool, error type, and UI control specified in the OpenSpec
   scenarios and work item is implemented as designed.
2. Edge cases (bounds, empty/zero-area shapes, flood-fill termination, undo/redo
   truncation, corrupt PNG errors) have explicit passing unit tests.
3. No features outside the minimal Paint feature set were bolted on unrequested.

Read the assigned `base..head` diff and exact-head gate record from
`<checkout>/.factory/context.json`. Return only this scorer's structured result and leave
repository files unchanged.
