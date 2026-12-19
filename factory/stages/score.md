# Stage: Score

Evaluate the `implement` stage output against every scorer in
`factory/scorers/*/scorer.md`.

## Procedure
1. Read `<checkout>/.factory/context.json`, inspect its `base..head` diff, and read the
   affected requirements and files. The controller supplies verified exact-head
   gate evidence (`scripts/in-container just gate`,
   `scripts/openspec validate --all --strict --no-interactive`, and when
   applicable `scripts/build-wasm` and `scripts/test-build-wiki`); the scorer
   cannot create or replace that record.
2. Evaluate only the assigned scorer rubric. Each scorer gets a separate
   disposable checkout and inference context.
3. Return a strict result with the assigned identity, scorer, verdict, finite
   score in `[0,1]`, evidence, and findings. Approval requires no unresolved
   findings and a score of at least `0.8`.
