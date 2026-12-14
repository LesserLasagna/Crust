# Proposal: End-to-End Feature Pipeline (`feature-pipeline`)

## Why

Crust now enforces OpenSpec validation (`scripts/factory-intake`), a strict
Rust container gate (`just gate`), and branch protection on `main`, and holds a
backlog of GitHub issues (`#1`-`#7`, `#10`). What is missing is a single
label-triggered **feature-pipeline** (`feature-pipeline` label) that walks a
GitHub issue deterministically through every board stage
(`triage -> spec -> implement -> score -> handoff -> done`), synchronizes issue
board labels and comments, and rejects stage transitions whose mechanical
checks have not passed.

## What Changes

- **Affected area**: `scripts/`, `.github/workflows/`, `factory/`, `openspec/`,
  `justfile`, `README.md` (`crust-core` and `crust-app` Rust code untouched).
- **`scripts/feature-pipeline`**: Bash orchestrator providing `sync-labels`,
  `start`, `status`, `advance`, and `run`, enforcing the stage state machine,
  mechanical guards (`scripts/factory-intake`, `just gate`, scorer bars
  `>= 0.8`, `scripts/openspec validate --strict`), atomic `stage:*` GitHub
  label transitions, terse board status comments, and optional Project #4 sync.
- **`scripts/test-feature-pipeline`**: Deterministic offline test suite
  exercising every valid transition, invalid stage jump, guard failure,
  `score -> implement` loop-back, and `blocked` / unblock workflow using
  sandboxed stubs (`FACTORY_GH_BIN`, `FACTORY_INTAKE_BIN`, `FACTORY_GATE_CMD`,
  `FACTORY_OPENSPEC_BIN`).
- **`.github/workflows/feature-pipeline.yml`**: Initializes `stage:triage` and
  posts the Crust Feature Pipeline board checklist automatically when an issue
  is labeled `feature-pipeline` (or via `workflow_dispatch`), and runs
  `scripts/test-feature-pipeline` in CI on pushes and pull requests.
- **Factory & Docs**: Adds `factory/automations/feature-pipeline/automation.md`,
  updates `factory/factory.yaml` with `board:` stage-to-label mappings and
  Project #4 metadata, and adds `test-pipeline` / `feature-pipeline` recipes to
  `justfile`.

## Out of Scope

- Running an always-on external daemon or webhook server outside GitHub Actions
  and local Swarm invocations.
- Multi-forge adapters beyond GitHub (`gh` CLI).
- Modifying Rust application crates (`crust-core` / `crust-app`).
