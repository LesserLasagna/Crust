# crust-mcp Specification

## Purpose

Defines Crust's full-fledged Model Context Protocol server (`crust-mcp`) exposing tools, resources, and prompts over stdio while delegating execution cleanly through `crust-cli`.

## Surface Parity

- Desktop GUI: interoperates with live `crust-app` sessions through `crust-cli` and `crust-api` so MCP tool calls update the desktop canvas live, target headless PNG files via `--file`, or inspect version metadata and explicit update checks (`About Crust` / `Check for Updates...`).
- WebAssembly: browser builds run the equivalent document operations (including alpha-composited image placement, selection resizing, and aligned/outlined text rendering) locally in-browser via `PaintAppState` and `crust-core`; `mcp-only:` the stdio JSON-RPC MCP server delegating to `crust-cli` applies to native desktop/CLI builds only.
- CLI/OpenAPI/MCP: maps the full `crust-cli` operation set (`canvas`, `draw`, `select`, `transform`, `history`, `view`, `state`, `version`, `update`) to typed MCP tools (`crust_get_meta`, `crust_check_updates`, and document tools) backed strictly by `crust-cli --json`.

## Requirements

### Requirement: Canvas Image Placement Tool
`crust-mcp` SHALL register the `canvas_place` MCP tool accepting `path` (required string), optional `at` (`{ x, y }`), optional `commit` (boolean), and optional `file` (headless target PNG), delegating strictly via argv to `crust-cli canvas place --json` with bounded timeout and zero shell interpolation.

#### Scenario: MCP canvas_place tool delegates to crust-cli canvas place
- GIVEN an initialized `crust-mcp` stdio session
- WHEN `tools/call` invokes `canvas_place` with `path`, optional `at`, optional `commit`, and optional `file`
- THEN `crust-mcp` spawns `crust-cli canvas place --path <path> [--at <x>,<y>] [--commit] [--file <file>] --json` and returns structured JSON tool content (or `isError: true` on CLI failure)

### Requirement: Selection Resize and Alpha-Aware Paste Tools
`crust-mcp` SHALL register `selection_resize` (`width`, `height`) and extend `selection_paste` (`at`, optional `width`, `height`, `alpha`), delegating strictly via argv to `crust-cli select resize --json` and `crust-cli select paste --json` with bounded timeouts and zero shell interpolation.

#### Scenario: MCP selection_resize and selection_paste delegate to crust-cli
- GIVEN an initialized `crust-mcp` stdio session
- WHEN `tools/call` invokes `selection_resize` or `selection_paste` with `width`, `height`, and `alpha`
- THEN `crust-mcp` spawns `crust-cli select resize` or `crust-cli select paste` with the corresponding argv flags and `--json` and returns structured JSON tool content (or `isError: true` on failure)

### Requirement: Aligned and Outlined Text Drawing Tool
`crust-mcp` SHALL extend the `draw_text` tool schema with optional `align` (`"left" | "center" | "right"`), `outline_width` (`0..=8`), and `outline_color` (`#RRGGBB` / `#RRGGBBAA`), delegating strictly via argv to `crust-cli draw text --json` with zero shell interpolation.

#### Scenario: MCP draw_text passes alignment and outline flags to crust-cli
- GIVEN an initialized `crust-mcp` stdio session
- WHEN `tools/call` invokes `draw_text` with `align`, `outline_width`, and `outline_color`
- THEN `crust-mcp` spawns `crust-cli draw text` with `--align`, `--outline-width`, `--outline-color`, and `--json` and returns structured JSON tool content (or `isError: true` on validation failure)

### Requirement: MCP Stdio Protocol and CLI-Backed Tool Execution
`crust-mcp` SHALL implement the JSON-RPC 2.0 MCP stdio protocol (`initialize`, `notifications/initialized`, `tools/list`, `tools/call`) covering the full `crust-cli` operation set (`canvas`, `draw`, `select`, `transform`, `history`, `view`, `state`) and delegating every tool strictly to `crust-cli --json` via direct argv spawning with bounded timeouts and zero shell interpolation.

#### Scenario: MCP tool invocation delegates strictly via argv to crust-cli
- GIVEN an MCP client completing `initialize` over stdio
- WHEN `tools/call` invokes `draw_shape` or `canvas_new` with JSON arguments
- THEN `crust-mcp` spawns `crust-cli` directly with typed argv flags and `--json` under a bounded timeout, returning parsed JSON tool content cleanly

### Requirement: MCP Resources and Guided Prompts
`crust-mcp` SHALL expose `resources/list` and `resources/read` for `crust://state` (JSON), `crust://canvas.png` (base64 PNG), and `crust://openapi.yaml`, alongside `prompts/list` and `prompts/get` for structured image editing workflows.

#### Scenario: Client inspects live canvas state, PNG image, and OpenAPI schema
- GIVEN an initialized MCP stdio session
- WHEN `resources/read` requests `crust://state`, `crust://canvas.png`, and `crust://openapi.yaml`, or `prompts/get` requests a drawing workflow
- THEN `crust-mcp` returns live state JSON, base64 PNG image content, the embedded OpenAPI 3.1 YAML specification, and the formatted workflow prompt

### Requirement: Metadata and On-Demand Update Check Tools
`crust-mcp` SHALL expose `-V`/`--version` and report `crust_core::version::release_version()` in MCP `initialize` `serverInfo.version`, alongside `crust_get_meta` (`crust-cli version --json`) and `crust_check_updates` (`crust-cli update check --json`) via direct argv invocation with zero background network traffic.

#### Scenario: MCP metadata and explicit update tools delegate cleanly through crust-cli
- GIVEN an initialized MCP stdio session
- WHEN `tools/call` invokes `crust_get_meta` or `crust_check_updates`
- THEN `crust-mcp` spawns `crust-cli version --json` or `crust-cli update check --json` directly with bounded timeouts and returns structured JSON containing version, license, repository, releases, wiki URL, and update availability

#### Scenario: MCP version flags and initialize serverInfo use shared release version
- GIVEN `crust-mcp` compiled with `CRUST_RELEASE_TAG=v0.1.0-main.42.g0123456` or without it
- WHEN `crust-mcp -V`, `crust-mcp --version`, or MCP `initialize` runs
- THEN stdout prints `crust-mcp <release_version>` and `initialize` returns `serverInfo.version` equal to `crust_core::version::release_version()`

### Requirement: Typed CLI-Backed MCP Tool Catalog
`crust-mcp` SHALL derive its typed MCP tool schemas and `crust-cli --json` argv mappings from the shared `crust-core` operation catalogue across meta/state (`health`, `state_get`, `crust_get_meta`, `crust_check_updates`), `canvas_*`, `draw_*`, `selection_*`, `transform_apply`, `history_*`, and `view_zoom`, accepting optional `file` on file-capable tools and rejecting explicit `file` on non-file-capable tools with JSON-RPC `-32602` before spawning `crust-cli`.

#### Scenario: MCP tool call validates parameters and spawns bounded crust-cli argv
- GIVEN an initialized `crust-mcp` stdio session
- WHEN a client sends `tools/call` for any documented tool (with optional `file` target only on file-capable tools)
- THEN `crust-mcp` translates the JSON payload into explicit `crust-cli` argv flags plus `--json` with zero shell interpolation and returns structured JSON tool content (or `isError: true` on CLI failure)

#### Scenario: Non-file-capable MCP tool rejects explicit file target before spawning
- GIVEN an initialized `crust-mcp` stdio session (including with a configured or discovered live session)
- WHEN a client calls a non-file-capable tool (such as `selection_delete`, `history_undo`, `crust_get_meta`, or `crust_check_updates`) with an explicit `file` argument
- THEN `crust-mcp` returns JSON-RPC `-32602` naming `file` and spawns zero `crust-cli` processes

### Requirement: Brush Tip Parameter for Stroke Tool
`crust-mcp` SHALL expose optional `tip` (`round`, `square`, `pixel_1px`, `diamond`, `dither`) on the `draw_stroke` MCP tool schema and forward `--tip <value>` directly via argv to `crust-cli --json` with zero shell interpolation.

#### Scenario: MCP draw_stroke forwards tip flag to crust-cli
- GIVEN an initialized `crust-mcp` stdio session
- WHEN `tools/call` invokes `draw_stroke` with `"tip": "dither"` and `"points"`
- THEN `crust-mcp` spawns `crust-cli draw stroke` with `--tip`, `dither`, and `--json` and returns structured JSON output (or `isError: true` on CLI failure)
