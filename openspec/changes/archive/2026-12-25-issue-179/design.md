# Design: Document Cache Volume Hygiene and Board Audit Commands

## Context

`docs/automation.md` serves as the primary operator guide for Crust's software factory. Its `## Prerequisites` section currently covers required GitHub secrets and variables, brokered worker inference isolation, and the baseline environment checks (`scripts/in-container just preflight`, `scripts/factory-readiness --offline`, and `scripts/factory-readiness --online --json`).

Two supporting operator maintenance workflows already exist in the repository but are not yet documented under `## Prerequisites`:
- **Cache volume hygiene**: `scripts/factory-volumes list` reports unused local per-run factory cache volumes, and `scripts/factory-volumes cleanup` removes matching unused local volumes without touching in-use, cluster, or unrelated volumes. Offline readiness surfaces leftover volumes via the `orphaned-volumes` check.
- **Board and label audits**: `scripts/feature-pipeline audit-project` verifies that Project #4 has all required built-in workflows enabled, and `scripts/feature-pipeline audit-labels --all --state all` audits every open and closed repository issue against the label taxonomy policy.

## Goals / Non-Goals

**Goals**

- Add a concise `### Cache volume hygiene and board audits` subsection under `## Prerequisites` in `docs/automation.md` (immediately before `## Execute and advance`).
- Document exact existing repository paths (`scripts/factory-volumes list`, `scripts/factory-volumes cleanup`, `scripts/feature-pipeline audit-project`, and `scripts/feature-pipeline audit-labels --all --state all`) and explain their relationship to `orphaned-volumes` offline readiness and Project #4 / label taxonomy hygiene.
- Keep all documentation edits compliant with `crates/xtask/src/docs.rs`, `typos`, `editorconfig-checker`, OpenSpec strict validation, and the full `scripts/in-container just gate`.

**Non-Goals**

- Changing behavior, flags, or implementation of `scripts/factory-volumes`, `scripts/feature-pipeline`, or `scripts/factory-readiness`.
- Modifying any Rust crate (`crust-core`, `crust-app`, `crust-cli`, `crust-mcp`, `crates/xtask`), `Cargo.toml`, `Cargo.lock`, `deny.toml`, or governance/control files.
- Adding end-user Paint features or altering Desktop GUI, WebAssembly, CLI, OpenAPI, or MCP surfaces.

## Decisions

### 1. Subsection Placement and Structure

Place `### Cache volume hygiene and board audits` at the end of `## Prerequisites` in `docs/automation.md`, right after the online readiness paragraph and before `## Execute and advance`. Present a brief explanation covering:
- Inspecting and removing unused local per-run factory cache volumes when offline readiness reports `orphaned-volumes` (`scripts/factory-volumes list` and `scripts/factory-volumes cleanup`, noting that in-use, cluster, and unrelated volumes remain untouched).
- Auditing Project #4 built-in workflows and repository issue label taxonomy (`scripts/feature-pipeline audit-project` and `scripts/feature-pipeline audit-labels --all --state all`).

Follow the explanation with a single `sh` fenced code block containing the four exact commands:

```sh
scripts/factory-volumes list
scripts/factory-volumes cleanup
scripts/feature-pipeline audit-project
scripts/feature-pipeline audit-labels --all --state all
```

### 2. Public API, Error Variants, and Coverage Impact

No public Rust types, functions, or error variants are added or modified by this documentation-only change. Workspace test suites and the >=90% line-coverage floor enforced by `just gate` remain unaffected.

### 3. Edge Cases and Verification Plan

- **Path and link checking (`crates/xtask/src/docs.rs`)**: Every repository path inside inline code spans and `sh` fenced blocks must exist on disk, and every relative Markdown link must resolve. Using exact existing paths (`scripts/factory-volumes`, `scripts/feature-pipeline`) and avoiding ephemeral unarchived change-directory links ensures `cargo xtask check` passes both before and after OpenSpec archival.
- **Formatting and spelling**: Keep UTF-8 LF endings, a trailing newline, and clean spelling verified by `editorconfig-checker` and `typos`.
- **Spec and gate verification**: Confirm `scripts/check-spec-first cross-specs`, `scripts/openspec validate --all --strict --no-interactive`, and `scripts/in-container just gate` (printing `gate: PASSED, every step ran`).

## Cross-Spec Impact

Extends `openspec/specs/factory-pipeline/spec.md` with one unique requirement (`Factory Operations Cache Hygiene and Board Audit Documentation`). All existing living capabilities under `openspec/specs/*/spec.md` and concurrent active change `harden-factory-autonomy` remain compatible with zero requirement title collisions.

## Surface Parity

- internal-only: documentation-only factory operations update to `docs/automation.md`; no changes to Desktop GUI (`crust-app`), WebAssembly (`wasm32`), CLI (`crust-cli`), OpenAPI (`openapi/crust-api.yaml`), or MCP (`crust-mcp`).
