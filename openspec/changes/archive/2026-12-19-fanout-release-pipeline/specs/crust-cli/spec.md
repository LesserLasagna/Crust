# Delta Specification: crust-cli

## MODIFIED Requirements

### Requirement: Version Metadata and Explicit Update Check Commands
`crust-cli` SHALL expose `-V`/`--version`, `crust-cli version` (matching `Help -> About Crust` / `GET /v1/meta`), and explicit `crust-cli update check` (matching `GET /v1/updates/check`). Version outputs MUST use `crust_core::version::release_version()`, support `--json` on subcommands, and perform zero background network calls on any other command.

#### Scenario: CLI version and explicit update check return structured JSON metadata
- GIVEN `crust-cli` invoked with `version --json` or explicit `update check --json`
- WHEN executed offline (`version`) or explicitly querying latest release metadata (`update check`)
- THEN `version --json` outputs `version`, `license`, `target`, `repository_url`, `releases_url`, and `wiki_url` with exit code `0`, and `update check --json` runs strictly on invocation and reports `current_version`, `latest_version`, `update_available`, `release_url`, and status cleanly

#### Scenario: CLI -V and --version flags match shared release version
- GIVEN `crust-cli` compiled with `CRUST_RELEASE_TAG=v0.1.0-main.42.g0123456` or without it
- WHEN `crust-cli -V` or `crust-cli --version` runs
- THEN stdout prints `crust-cli <release_version>` matching `crust_core::version::release_version()` and `version --json` with exit code `0`
