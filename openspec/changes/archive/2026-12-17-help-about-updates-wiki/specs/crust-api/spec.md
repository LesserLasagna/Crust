# Delta Specification: crust-api Metadata and Update Check (#88)

## ADDED Requirements

### Requirement: Metadata and On-Demand Update Check Endpoints
`crust-api` SHALL expose `GET /v1/meta` returning build metadata (`version`, `license`, `target`, `repository_url`, `releases_url`, `wiki_url`) and `GET /v1/updates/check` performing an explicit on-demand check against GitHub `releases/latest` (never background polling) as defined in `openapi/crust-api.yaml`.

#### Scenario: Metadata and explicit update check respond cleanly over OpenAPI contract
- GIVEN an authenticated `crust-api` session matching `openapi/crust-api.yaml`
- WHEN `GET /v1/meta` or explicit `GET /v1/updates/check` is requested
- THEN `GET /v1/meta` returns `AppMetadataResponse` (`200`) and `GET /v1/updates/check` executes strictly on request to return `UpdateCheckResponse` (`200`) without automatic background polling
