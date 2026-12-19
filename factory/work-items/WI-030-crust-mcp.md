# Work Item WI-030: Full-Fledged `crust-mcp` Server Backed by `crust-cli` (#68)

- **Issue:** #68 (`feat(mcp): build full-fledged crust-mcp server backed by crust-cli`)
- **Stage:** `done`
- **Owner:** LesserLasagna
- **Spec:** `openspec/changes/archive/2026-12-18-crust-mcp/` -> `openspec/specs/crust-mcp/spec.md`

## Acceptance Criteria

1. Workspace includes `crates/crust-mcp` (`[lib]` + `[[bin]] name = "crust-mcp"`) depending only on existing workspace crate `serde_json` (zero new crates).
2. Implements the JSON-RPC 2.0 MCP stdio server lifecycle (`initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`, `resources/list`, `resources/read`, `prompts/list`, `prompts/get`) with standard JSON-RPC error codes.
3. Exposes MCP tools covering the full `crust-cli` operation set (`health`, `state_get`, `crust_get_meta`, `crust_check_updates`, `canvas_*`, `draw_*`, `selection_*`, `transform_apply`, `history_*`, `view_zoom`) delegating strictly to `crust-cli --json` via direct bounded argv subprocess invocation with zero shell interpolation.
4. Exposes `crust://state`, `crust://canvas.png` (base64 PNG blob), and `crust://openapi.yaml` resources plus guided image-editing prompts (`pixel_art_sprite`, `annotate_screenshot`, `inspect_and_transform`).
5. Unit, protocol, and real bounded subprocess runner tests pass all workspace lints and `just gate` (>= 90% line coverage).
