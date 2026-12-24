# Proposal: Harden dev and CI helper scripts

## Why

Helper scripts that run Docker containers or smoke-test the Rust LSP should not
inherit ambient Docker endpoints/TLS overrides, run OpenSpec validators with
default network/capabilities or unvalidated image flags, or place `stderr.log`
inside an extracted checkout directory.

## What Changes

- Pin `scripts/in-container`, build cleanup, and orphan recovery to
  `--context default` with `--env-file /dev/null` and strip `DOCKER_HOST`,
  `DOCKER_TLS_VERIFY`, `DOCKER_CERT_PATH`, and `COMPOSE_*` overrides.
- Reconcile owner-labeled fallback validator containers on their inherited
  endpoint during `remove_owned_build` without touching remote volumes, and keep
  the Droid compatibility probe aligned with the worker Docker endpoint.
- Run `scripts/openspec` Docker fallback with `--network=none`,
  `--cap-drop=ALL`, and `--security-opt no-new-privileges:true`, and reject
  empty (`""`) or flag-like (`-*`) `OPENSPEC_IMAGE` values before calling Docker.
- Isolate `scripts/check-rust-lsp` workspace extraction (`workspace/`) and
  `stderr.log` as separate entries under a `0700` scratch directory using
  `tar --no-overwrite-dir`.

## Cross-Spec Impact

Extends `openspec/specs/quality-gate/spec.md` alongside existing
`scripts/in-container` gate-target serialization without altering
`factory-pipeline`, `error-insight`, `png-io`, `canvas-core`, or `paint-ui`
requirements.

## Surface Parity

internal-only: Dev and CI helper script hardening changes no Desktop GUI,
WebAssembly, CLI, OpenAPI, or MCP application behavior.
