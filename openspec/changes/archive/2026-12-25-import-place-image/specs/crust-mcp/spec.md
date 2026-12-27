# Delta Specification: crust-mcp

## ADDED Requirements

### Requirement: Canvas Image Placement Tool
`crust-mcp` SHALL register the `canvas_place` MCP tool accepting `path` (required string), optional `at` (`{ x, y }`), optional `commit` (boolean), and optional `file` (headless target PNG), delegating strictly via argv to `crust-cli canvas place --json` with bounded timeout and zero shell interpolation.

#### Scenario: MCP canvas_place tool delegates to crust-cli canvas place
- GIVEN an initialized `crust-mcp` stdio session
- WHEN `tools/call` invokes `canvas_place` with `path`, optional `at`, optional `commit`, and optional `file`
- THEN `crust-mcp` spawns `crust-cli canvas place --path <path> [--at <x>,<y>] [--commit] [--file <file>] --json` and returns structured JSON tool content (or `isError: true` on CLI failure)
