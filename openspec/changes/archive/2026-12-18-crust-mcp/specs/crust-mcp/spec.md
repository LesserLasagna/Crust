# crust-mcp Delta Specification

## ADDED Requirements

### Requirement: Typed CLI-Backed MCP Tool Catalog
`crust-mcp` SHALL register typed MCP tools for `health`, `state_get`, `crust_get_meta`, `crust_check_updates`, `canvas_new`, `canvas_open`, `canvas_save`, `canvas_resize`, `canvas_clear`, `canvas_png`, `draw_stroke`, `draw_shape`, `draw_fill`, `draw_text`, `draw_eyedropper`, `selection_set`, `selection_move`, `selection_commit`, `selection_cancel`, `selection_cut`, `selection_copy`, `selection_paste`, `selection_delete`, `selection_crop`, `transform_apply`, `history_undo`, `history_redo`, and `view_zoom`, translating every invocation to direct bounded argv execution of `crust-cli --json` and accepting an optional per-call `file` path for headless execution.

#### Scenario: MCP tool call validates parameters and spawns bounded crust-cli argv
- GIVEN an initialized `crust-mcp` stdio session
- WHEN a client sends `tools/call` for any documented tool with optional `file` target
- THEN `crust-mcp` translates the JSON payload into explicit `crust-cli` argv flags plus `--json` with zero shell interpolation and returns structured JSON tool content (or `isError: true` on CLI failure)
