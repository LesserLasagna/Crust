---
name: Implementation Code Quality
description: Evaluates whether implementation runs produce merge-ready Rust diffs passing the strict gate.
stages:
  - score
labels:
  - value: approve
    score: 1.0
    description: Diff is minimal, idiomatic Rust 2024, follows Cargo.lints.toml, and passes full just gate.
  - value: revise
    score: 0.5
    description: Core logic works but has lint suppressions, missing docs, weak edge-case tests, or incomplete gate output.
  - value: block
    score: 0.0
    description: Fails gate, introduces unsafe/panics/unchecked indexing, modifies out-of-scope files, or includes AI commit trailers.
passingScore: 0.8
samplingRate: 100
---

# Rubric

Evaluate the feature branch as a strict Rust maintainer:
1. Diff is focused on the active work item without unrelated churn.
2. Zero `unsafe`, zero panics/unwraps/unchecked indexing in non-test code, and
   zero unexplained `#[allow]` attributes.
3. Conventional Commit messages using the configured Git identity and no AI trailers.
4. `scripts/in-container just gate` ran on the committed tip and passed all
   steps including `clippy`, `doc`, `deny`, `machete`, and >= 90% coverage; domain
   and UI state logic are not duplicated across `cfg(target_arch = "wasm32")`
   vs `cfg(not(target_arch = "wasm32"))`, and `scripts/build-wasm` /
   `scripts/test-build-wiki` pass when applicable.

The exact-head gate record in `<checkout>/.factory/context.json` is controller-owned.
Return only the assigned scorer's structured result and leave files unchanged.
