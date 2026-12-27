# Delta Specification: crust-mcp

## ADDED Requirements

### Requirement: Selection Resize and Alpha-Aware Paste Tools
`crust-mcp` SHALL register `selection_resize` (`width`, `height`) and extend `selection_paste` (`at`, optional `width`, `height`, `alpha`), delegating strictly via argv to `crust-cli select resize --json` and `crust-cli select paste --json` with bounded timeouts and zero shell interpolation.

#### Scenario: MCP selection_resize and selection_paste delegate to crust-cli
- GIVEN an initialized `crust-mcp` stdio session
- WHEN `tools/call` invokes `selection_resize` or `selection_paste` with `width`, `height`, and `alpha`
- THEN `crust-mcp` spawns `crust-cli select resize` or `crust-cli select paste` with the corresponding argv flags and `--json` and returns structured JSON tool content (or `isError: true` on failure)
