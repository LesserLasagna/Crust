# crust-mcp Specification

## Purpose

Defines Crust's full-fledged Model Context Protocol server (`crust-mcp`) exposing tools, resources, and prompts over stdio while delegating execution cleanly through `crust-cli`.

## Surface Parity

- Desktop GUI: interoperates with live `crust-app` sessions through `crust-cli` and `crust-api` so MCP tool calls update the desktop canvas live or target headless PNG files via `--file`.
- CLI/OpenAPI/MCP: maps the full `crust-cli` operation set (`canvas`, `draw`, `select`, `transform`, `history`, `view`, `state`) to typed MCP tools backed strictly by `crust-cli --json`.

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
