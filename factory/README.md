# Crust Open Factory Spec

This directory defines Crust's software factory according to the
[Open Factory Spec](https://github.com/warpdotdev/open-factory-spec)
(`schemaVersion: "0.1"`).

## Layout

- `factory.yaml` — Root manifest, repository scope, runner defaults, and
  the 5-stage blueprint (`triage -> spec -> implement -> score -> handoff`).
- `runners/rust-devcontainer.yaml` — Pinned container execution environment
  matching `.devcontainer/compose.yaml`.
- `workers/` — Role definitions (`foreman`, `architect`, `implementer`,
  `reviewer`).
- `stages/` — Stage-level prompt contracts referenced by the blueprint.
- `scorers/` — Quality and spec-conformance rubrics with a `0.8` passing bar.
- `automations/` — Declarative GitHub issue triage trigger.
- `work-items/` — Ordered backlog items built by the factory (`WI-001`..`WI-004`).

## Local Execution via Swarm

Antigravity Swarm acts as the local runtime for this factory:

1. The Swarm coordinator acts as the `foreman`.
2. Specialist Swarm workers (`architect`, `implementer`, `reviewer`) read their
   respective `worker.md`, `stages/*.md`, and `scorers/*.md` files.
3. Work items progress through `triage -> spec -> implement -> score -> handoff`
   with isolated feature branches merged into `main` only after both scorers
   approve (`>= 0.8`) and `scripts/in-container just gate` passes.
4. No work item may enter `implement` without passing
   `scripts/factory-intake <change-name>` (enforcing complete `proposal.md`,
   `design.md`, `tasks.md`, delta `specs/*/spec.md`, and
   `openspec validate --strict`).
5. Living capability specs live in `../openspec/specs/` and new feature deltas
   use `../openspec/changes/` validated by `scripts/openspec validate --all --strict`.
