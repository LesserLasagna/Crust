# Delta Specification: crust-mcp

## ADDED Requirements

### Requirement: Aligned and Outlined Text Drawing Tool
`crust-mcp` SHALL extend the `draw_text` tool schema with optional `align` (`"left" | "center" | "right"`), `outline_width` (`0..=8`), and `outline_color` (`#RRGGBB` / `#RRGGBBAA`), delegating strictly via argv to `crust-cli draw text --json` with zero shell interpolation.

#### Scenario: MCP draw_text passes alignment and outline flags to crust-cli
- GIVEN an initialized `crust-mcp` stdio session
- WHEN `tools/call` invokes `draw_text` with `align`, `outline_width`, and `outline_color`
- THEN `crust-mcp` spawns `crust-cli draw text` with `--align`, `--outline-width`, `--outline-color`, and `--json` and returns structured JSON tool content (or `isError: true` on validation failure)
