# Delta Specification: crust-cli Version and Update Check (#88)

## ADDED Requirements

### Requirement: Version Metadata and Explicit Update Check Commands
`crust-cli` SHALL expose `crust-cli version` (equivalent to `Help -> About Crust` / `GET /v1/meta`) and `crust-cli update check` (equivalent to explicit `Help -> Check for Updates...` / `GET /v1/updates/check`), supporting `--json` structured output and performing zero background network calls when running any other command.

#### Scenario: CLI version and explicit update check return structured JSON metadata
- GIVEN `crust-cli` invoked with `version --json` or explicit `update check --json`
- WHEN executed offline (`version`) or explicitly querying latest release metadata (`update check`)
- THEN `version --json` outputs `version`, `license`, `target`, `repository_url`, `releases_url`, and `wiki_url` with exit code `0`, and `update check --json` runs strictly on invocation and reports `current_version`, `latest_version`, `update_available`, `release_url`, and status cleanly
