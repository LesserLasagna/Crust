# crust-cli Specification

## Purpose

Defines Crust's full-featured CLI (`crust-cli`) providing complete scriptable parity across canvas, drawing, selection, transform, history, view, state, and OpenAPI operations.

## Surface Parity

- Desktop GUI: mirrors every canvas, drawing, selection, transform, history, view, version/metadata (`About Crust`), and explicit on-demand update check (`Check for Updates...`) capability of `crust-app` via either the live `crust-api` loopback server or offline `crust-core` headless execution.
- CLI/OpenAPI/MCP: exposes the `canvas`, `draw`, `select`, `transform`, `history`, `view`, `state`, `version`, `update`, and `openapi` command tree directly and backs all `crust-mcp` tool execution.
- WebAssembly: `cli-only:` live session discovery and its trust checks apply to native `crust-cli` / `crust-mcp` only; browser builds publish no `session.json` and run no CLI.

## Requirements

### Requirement: Canvas Image Placement Subcommand
`crust-cli` SHALL expose `canvas place --path <file.png> [--at <x,y>] [--commit]` in both live HTTP session mode (`POST /v1/canvas/place`) and `--file <target.png>` headless mode, validating PNG bounds/budget via `Canvas::load_png`, auto-expanding the canvas if larger, and alpha-compositing the placed image at `--at` (default `0,0`).

#### Scenario: Headless and live canvas place composite PNG at target coordinates
- GIVEN a target canvas (via `--file` or a live `crust` session) and a valid source PNG file with transparent and opaque pixels
- WHEN `crust-cli canvas place --path <src.png> --at 10,20 --json` runs (with `--commit` in live mode)
- THEN headless mode composites the source PNG onto the target canvas at `(10, 20)` with Porter-Duff `source-over` alpha blending and saves the updated PNG, live mode dispatches `POST /v1/canvas/place` with Bearer auth, and invalid paths or oversized PNG files exit non-zero without mutating the target

### Requirement: Selection Resize and Alpha-Aware Paste Subcommands
`crust-cli` SHALL expose `select resize --width <W> --height <H>` and extend `select paste [--at <x,y>] [--width <W> --height <H>] [--alpha]` in live HTTP session mode, validating dimensions and dispatching `POST /v1/selection/resize` and `POST /v1/selection/paste` with Bearer auth.

#### Scenario: CLI select resize and select paste with dimensions and alpha dispatch live routes
- GIVEN a live `crust` session with an active selection or clipboard image
- WHEN `crust-cli select resize --width 40 --height 30 --json` or `crust-cli select paste --at 5,6 --width 20 --height 15 --alpha --json` runs
- THEN `crust-cli` sends `POST /v1/selection/resize` or `POST /v1/selection/paste` with the matching JSON payload and exits `0` on success (or exits non-zero without mutating state on invalid dimensions or headless mode)

### Requirement: Aligned and Outlined CLI Text Drawing
`crust-cli draw text` SHALL accept optional `--align <left|center|right>`, `--outline-width <0..=8>`, and `--outline-color <HEX>` flags in both live HTTP (`POST /v1/draw/text`) and `--file` headless modes, rejecting invalid alignment values or out-of-range outline widths with exit code `2`.

#### Scenario: CLI draw text renders aligned outlined multi-line text headlessly and live
- GIVEN a target canvas (`--file` or live session) and multi-line text
- WHEN `crust-cli draw text --x 40 --y 20 --text $'TOP\nBOTTOM' --align center --outline-width 2 --outline-color '#000000' --json` runs
- THEN headless mode renders via `draw_text_styled`, live mode sends `align`, `outline_width`, and `outline_color` to `POST /v1/draw/text`, and invalid `--align` or `--outline-width 9` exits with code `2`

### Requirement: Full-Coverage CLI Command Tree and JSON Output
`crust-cli` SHALL expose `health`, `state`, `canvas`, `draw`, `select`, `transform`, `history`, `view`, and `openapi` subcommands derived from `crust_core::catalog` and `PaintOperation` with full feature parity with `crust-app`, supporting `--json` structured output and deterministic exit codes (`0` ok, `1` runtime/API error, `2` usage/validation error).

#### Scenario: Subcommands emit machine-readable JSON and deterministic exit codes
- GIVEN `crust-cli` invoked with valid arguments vs malformed flags or invalid coordinates
- WHEN `--json` is passed for a valid command or invalid CLI usage is supplied
- THEN valid invocations print valid JSON on stdout with exit code `0` and invalid CLI usage prints diagnostics on stderr with exit code `2`

### Requirement: Live Session and Headless File Execution Modes
`crust-cli` SHALL connect by default to a running `crust` session via `$XDG_RUNTIME_DIR/crust/session.json` (or `/tmp/crust-runtime-<uid>/crust/session.json` on Linux when `XDG_RUNTIME_DIR` is unset) using the OpenAPI HTTP contract, and SHALL support `--file <path.png>` headless execution directly against `crust-core` without a display server.

#### Scenario: Live HTTP session control and offline headless PNG editing
- GIVEN either a live `session.json` pointing to `crust-app` or `--file /tmp/work.png` with no display server
- WHEN `crust-cli draw shape --kind rect` (or matching stroke, shape, text, or `canvas place --commit` commands) runs under the default palette with `--json`
- THEN live mode calls the corresponding `POST /v1/draw/*` or `POST /v1/canvas/place` endpoint with the Bearer token, headless `--file` mode delegates to the same `crust-core` whole operations, and, for identical starting pixels, no pending live edits, and inputs accepted by both modes (including live renderer texture limits), both produce byte-identical PNG output and exit `0`

#### Scenario: Automatic discovery refuses a session file other users could have written
- GIVEN a Unix system (the current user is established through `/proc/self` because `unsafe_code` is forbidden, so Linux supports automatic discovery and Unix systems without `/proc` fail closed) where `$XDG_RUNTIME_DIR/crust` is a symbolic link, is writable by group or others, or is not owned by the current user, or where `session.json` is a symbolic link, not a regular file, not owned by the current user, has permissions other than `0600`, or is larger than 64 KiB, or where the current user cannot be established
- WHEN `crust-cli` (directly or through `crust-mcp`) resolves a live session without `--session`, `--url`, or `--file`, including for `update check`
- THEN it exits with a runtime error naming the refused file and sends no request (and `update check` returns the refusal instead of falling back to GitHub), checks ownership and permissions on the opened file it reads, never modifies or deletes anything in that directory, and still accepts an explicit `--session <path>` or `--url` with a token

#### Scenario: Automatic discovery uses per-user fallback directory when XDG_RUNTIME_DIR is unset
- GIVEN a Linux system where `XDG_RUNTIME_DIR` is unset or empty and `/tmp/crust-runtime-<uid>/crust/session.json` satisfies ownership, non-symlink, and `0700`/`0600` permission checks
- WHEN `crust-cli` (directly or through `crust-mcp`) runs without `--session`, `--url`, or `--file`
- THEN it auto-discovers `/tmp/crust-runtime-<uid>/crust/session.json` and executes against the live `crust` session

### Requirement: Version Metadata and Explicit Update Check Commands
`crust-cli` SHALL expose `-V`/`--version`, `crust-cli version` (matching `Help -> About Crust` / `GET /v1/meta`), and explicit `crust-cli update check` (matching `GET /v1/updates/check`). Version outputs MUST use `crust_core::version::release_version()`, support `--json` on subcommands, and perform zero background network calls on any other command.

#### Scenario: CLI version and explicit update check return structured JSON metadata
- GIVEN `crust-cli` invoked with `version --json` or explicit `update check --json`
- WHEN executed offline (`version`) or explicitly querying latest release metadata (`update check`)
- THEN `version --json` outputs `version`, `license`, `target`, `repository_url`, `releases_url`, and `wiki_url` with exit code `0`, and `update check --json` runs strictly on invocation and reports `current_version`, `latest_version`, `update_available`, `release_url`, and status cleanly

#### Scenario: CLI -V and --version flags match shared release version
- GIVEN `crust-cli` compiled with `CRUST_RELEASE_TAG=v0.1.0-main.42.g0123456` or without it
- WHEN `crust-cli -V` or `crust-cli --version` runs
- THEN stdout prints `crust-cli <release_version>` matching `crust_core::version::release_version()` and `version --json` with exit code `0`

### Requirement: Brush Tip Flag for Stroke Drawing
`crust-cli draw stroke` SHALL accept optional `--tip <round|square|pixel_1px|diamond|dither>` (default `round`) in both live HTTP session mode (`POST /v1/draw/stroke`, omitting `"tip"` when `round` for compatibility with older desktop sessions and sending `"tip"` for non-`round` tips) and `--file` headless mode (`draw_brush_stamp_styled`), include `brush_tip` in headless state JSON, and exit with code `2` on unknown `--tip` values.

#### Scenario: CLI draw stroke renders brush tips headlessly and forwards tip in live mode
- GIVEN a target PNG via `--file` or a live `crust` session
- WHEN `crust-cli draw stroke --tip square --size 5 --point 4,4 --json` runs
- THEN headless mode rasterizes a `5x5` square stamp and emits `brush_tip` in state JSON, while live mode sends `"tip": "square"` to `POST /v1/draw/stroke`

#### Scenario: Invalid CLI --tip exits with code 2
- GIVEN `crust-cli draw stroke --tip triangle --point 0,0`
- WHEN CLI argument parsing runs
- THEN stderr reports the invalid tip value and the process exits with code `2`
