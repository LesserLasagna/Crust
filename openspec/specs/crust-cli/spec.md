# crust-cli Specification

## Purpose

Defines Crust's full-featured CLI (`crust-cli`) providing complete scriptable parity across canvas, drawing, selection, transform, history, view, state, and OpenAPI operations.

## Requirements

### Requirement: Full-Coverage CLI Command Tree and JSON Output
`crust-cli` SHALL expose `canvas`, `draw`, `select`, `transform`, `history`, `view`, `state`, and `openapi` subcommands providing full feature parity with `crust-app`, supporting `--json` structured output and deterministic exit codes (`0` ok, `1` runtime/API error, `2` usage/validation error).

#### Scenario: Subcommands emit machine-readable JSON and deterministic exit codes
- GIVEN `crust-cli` invoked with valid arguments vs malformed flags or invalid coordinates
- WHEN `--json` is passed for a valid command or invalid CLI usage is supplied
- THEN valid invocations print valid JSON on stdout with exit code `0` and invalid CLI usage prints diagnostics on stderr with exit code `2`

### Requirement: Live Session and Headless File Execution Modes
`crust-cli` SHALL connect by default to a running `crust` session via `$XDG_RUNTIME_DIR/crust/session.json` using the OpenAPI HTTP contract, and SHALL support `--file <path.png>` headless execution directly against `crust-core` without a display server.

#### Scenario: Live HTTP session control and offline headless PNG editing
- GIVEN either a live `session.json` pointing to `crust-app` or `--file /tmp/work.png` with no display server
- WHEN `crust-cli draw rect` runs with coordinates and `--json`
- THEN live mode calls `POST /v1/draw/shape` with the Bearer token, and headless `--file` mode loads, mutates, saves the PNG via `crust-core`, and exits `0`
