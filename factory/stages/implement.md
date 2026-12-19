# Stage: Implement

Implement the assigned work item in the controller's disposable checkout.

## Rules
- Spec-first rule: never write or modify implementation code before the corresponding OpenSpec capability spec or active change delta exists and passes `scripts/check-spec-first cross-specs`.
- The controller has verified `scripts/factory-intake <change-name>` before
  launch. Read the admitted artifacts before writing implementation code.
- Follow the approved OpenSpec change artifacts (`openspec/changes/`), living
  capabilities (`openspec/specs/`), `openapi/crust-api.yaml`, `docs/specs/`, and
  work-item criteria in this default **7-step Core+CLI-first order** (skipping
  only surfaces with an explicit justified `## Surface Parity` exception):
  1. **Spec-first**: approved OpenSpec change passing `scripts/factory-intake`.
  2. **Core + CLI-first (TDD)**: implement pure domain logic in `crust-core`
     and headless/HTTP parity in `crust-cli` (`openapi/crust-api.yaml` and
     `crust-mcp` backed by `crust-cli --json`) with failing-first tests.
  3. **Desktop (TDD)**: wire shared `PaintAppState` / native adapters and
     verify with headless `egui_kittest` tests.
  4. **WebAssembly (TDD/build)**: wire/verify `PaintAppState` and `wasm32`
     adapters, then run `scripts/build-wasm` and `scripts/test-deploy-web`.
  5. **E2E & gate**: run cross-surface E2E checks and confirm
     `scripts/in-container just gate` prints `gate: PASSED, every step ran`
     with >=90% line coverage.
  6. **Docs**: update `README.md`, `CONTRIBUTING.md`, `docs/architecture.md`,
     and relevant runbooks when behavior, flags, or workflows change.
  7. **Auto-Wiki**: update `scripts/build-wiki` when tools, shortcuts, or
     desktop/browser workflows change, and verify `scripts/test-build-wiki`.
- Obey `Cargo.lints.toml` strictly (`unsafe_code = "forbid"`, no `unwrap`,
  `expect`, `panic`, `todo`, `dbg!`, `println!`, `eprintln!`, or unchecked
  indexing/slicing `[i]` in non-test code; document every public item).
- Write thorough unit/integration tests so `scripts/in-container just gate`
  passes with zero warnings and >=90% line coverage.
- Complete each implemented task in the assigned change's `tasks.md`.
- Return the exact assigned head and modified files in `<checkout>/.factory/result.json`.
  The controller adopts files, commits with its configured Git identity, and
  runs the full gate. A worker exit or a claimed gate result cannot advance a stage.
