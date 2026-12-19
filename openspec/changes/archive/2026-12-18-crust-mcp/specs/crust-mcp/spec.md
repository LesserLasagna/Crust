# crust-mcp Delta Specification

## ADDED Requirements

### Requirement: Typed CLI-Backed MCP Tool Catalog
`crust-mcp` SHALL register typed MCP tools across meta/state (`health`, `state_get`, `crust_get_meta`, `crust_check_updates`), `canvas_*` (`new`, `open`, `save`, `resize`, `clear`, `png`), `draw_*` (`stroke`, `shape`, `fill`, `text`, `eyedropper`), `selection_*` (`set`, `move`, `commit`, `cancel`, `cut`, `copy`, `paste`, `delete`, `crop`), `transform_apply`, `history_*` (`undo`, `redo`), and `view_zoom`, delegating via `crust-cli --json` with optional `file` target.

#### Scenario: MCP tool call validates parameters and spawns bounded crust-cli argv
- GIVEN an initialized `crust-mcp` stdio session
- WHEN a client sends `tools/call` for any documented tool with optional `file` target
- THEN `crust-mcp` translates the JSON payload into explicit `crust-cli` argv flags plus `--json` with zero shell interpolation and returns structured JSON tool content (or `isError: true` on CLI failure)
