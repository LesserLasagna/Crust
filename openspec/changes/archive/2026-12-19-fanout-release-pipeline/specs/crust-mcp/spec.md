# Delta Specification: crust-mcp

## MODIFIED Requirements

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
