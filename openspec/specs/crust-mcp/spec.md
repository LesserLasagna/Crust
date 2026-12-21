# crust-mcp Specification

## Purpose

Defines Crust's full-fledged Model Context Protocol server (`crust-mcp`) exposing tools, resources, and prompts over stdio while delegating execution cleanly through `crust-cli`.

## Surface Parity

- Desktop GUI: interoperates with live `crust-app` sessions through `crust-cli` and `crust-api` so MCP tool calls update the desktop canvas live, target headless PNG files via `--file`, or inspect version metadata and explicit update checks (`About Crust` / `Check for Updates...`).
- CLI/OpenAPI/MCP: maps the full `crust-cli` operation set (`canvas`, `draw`, `select`, `transform`, `history`, `view`, `state`, `version`, `update`) to typed MCP tools (`crust_get_meta`, `crust_check_updates`, and document tools) backed strictly by `crust-cli --json`.

## Requirements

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
`crust-mcp` SHALL register typed MCP tools across meta/state (`health`, `state_get`, `crust_get_meta`, `crust_check_updates`), `canvas_*` (`new`, `open`, `save`, `resize`, `clear`, `png`), `draw_*` (`stroke`, `shape`, `fill`, `text`, `eyedropper`), `selection_*` (`set`, `move`, `commit`, `cancel`, `cut`, `copy`, `paste`, `delete`, `crop`), `transform_apply`, `history_*` (`undo`, `redo`), and `view_zoom`, delegating via `crust-cli --json` with optional `file` target.

#### Scenario: MCP tool call validates parameters and spawns bounded crust-cli argv
- GIVEN an initialized `crust-mcp` stdio session
- WHEN a client sends `tools/call` for any documented tool with optional `file` target
- THEN `crust-mcp` translates the JSON payload into explicit `crust-cli` argv flags plus `--json` with zero shell interpolation and returns structured JSON tool content (or `isError: true` on CLI failure)
