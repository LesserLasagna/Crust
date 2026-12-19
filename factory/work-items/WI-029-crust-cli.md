# Work Item WI-029: Full-Coverage `crust-cli` for Live OpenAPI & Headless Modes (#67)

- **Issue:** #67 (`feat(cli): build full crust-cli covering live OpenAPI and headless modes`)
- **Stage:** `done`
- **Owner:** LesserLasagna
- **Spec:** `openspec/changes/archive/2026-12-18-crust-cli/` -> `openspec/specs/crust-cli/spec.md`

## Acceptance Criteria

1. Workspace includes `crates/crust-cli` with `[lib]` + `[[bin]] name = "crust-cli"` using only existing workspace crates (`crust-core`, `serde_json`, `ureq` — zero new crates).
2. Exposes `health`, `state`, `version`, `update check`, `openapi`, `canvas`, `draw`, `select`, `transform`, `history`, and `view zoom` subcommands with `--json` structured output and deterministic exit codes (`0` ok, `1` runtime/API/I/O error, `2` usage/validation error).
3. Live mode resolves `--url`/`--token`, `--session <path>`, or `$XDG_RUNTIME_DIR/crust/session.json` and drives the embedded `crust-api` loopback server via `ureq` with `Authorization: Bearer <token>`.
4. Headless `--file <path.png>` mode mutates and inspects PNG images directly via `crust-core` without a display server or network calls, and `version`/`openapi` run offline.
5. Parser, mock-HTTP live client, and headless PNG integration tests pass all workspace lints and `just gate` (>= 90% line coverage).
