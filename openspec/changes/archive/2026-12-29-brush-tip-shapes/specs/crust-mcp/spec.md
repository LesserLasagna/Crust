## ADDED Requirements

### Requirement: Brush Tip Parameter for Stroke Tool
`crust-mcp` SHALL expose optional `tip` (`round`, `square`, `pixel_1px`, `diamond`, `dither`) on the `draw_stroke` MCP tool schema and forward `--tip <value>` directly via argv to `crust-cli --json` with zero shell interpolation.

#### Scenario: MCP draw_stroke forwards tip flag to crust-cli
- GIVEN an initialized `crust-mcp` stdio session
- WHEN `tools/call` invokes `draw_stroke` with `"tip": "dither"` and `"points"`
- THEN `crust-mcp` spawns `crust-cli draw stroke` with `--tip`, `dither`, and `--json` and returns structured JSON output (or `isError: true` on CLI failure)
