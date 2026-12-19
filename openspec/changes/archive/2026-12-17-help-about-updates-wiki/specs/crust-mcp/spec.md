# Delta Specification: crust-mcp Metadata and Update Check (#88)

## ADDED Requirements

### Requirement: Metadata and On-Demand Update Check Tools
`crust-mcp` SHALL expose `crust_get_meta` (delegating to `crust-cli version --json`) and `crust_check_updates` (delegating to `crust-cli update check --json`) via direct argv invocation so clients receive the same build/Wiki/update metadata as `crust-app` `Help` actions without background network traffic.

#### Scenario: MCP metadata and explicit update tools delegate cleanly through crust-cli
- GIVEN an initialized MCP stdio session
- WHEN `tools/call` invokes `crust_get_meta` or `crust_check_updates`
- THEN `crust-mcp` spawns `crust-cli version --json` or `crust-cli update check --json` directly with bounded timeouts and returns structured JSON containing version, license, repository, releases, wiki URL, and update availability
