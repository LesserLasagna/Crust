# Delta Specification: Full-Coverage crust-cli Crate (#67)

## MODIFIED Requirements

### Requirement: Full-Coverage CLI Command Tree and JSON Output
`crust-cli` SHALL expose `health`, `state`, `canvas`, `draw`, `select`, `transform`, `history`, `view`, and `openapi` subcommands providing full feature parity with `crust-app`, supporting `--json` structured output and deterministic exit codes (`0` ok, `1` runtime/API error, `2` usage/validation error).

#### Scenario: Subcommands emit machine-readable JSON and deterministic exit codes
- GIVEN `crust-cli` invoked with valid arguments vs malformed flags or invalid coordinates
- WHEN `--json` is passed for a valid command or invalid CLI usage is supplied
- THEN valid invocations print valid JSON on stdout with exit code `0` and invalid CLI usage prints diagnostics on stderr with exit code `2`
