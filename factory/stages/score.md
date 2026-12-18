# Stage: Score

Evaluate the `implement` stage output against every scorer in
`factory/scorers/*/scorer.md`.

## Procedure
1. Inspect the feature branch diff against `main` and read modified files.
2. Verify that `scripts/in-container just gate`,
   `scripts/openspec validate --all --strict --no-interactive`,
   `scripts/build-wasm` (when `crust-core`, `crust-app`, or `web/` changed), and
   `scripts/test-build-wiki` (when docs, specs, tools, or workflows changed)
   passed without skipped steps or relaxed assertions.
3. Grade both `code-quality` and `spec-conformance` rubrics independently.
4. Emit structured verdicts (`approve`, `revise`, or `block`) with numeric scores
   (`0.0` - `1.0`). Both scorers must score `>= 0.8` to advance to `handoff`.
