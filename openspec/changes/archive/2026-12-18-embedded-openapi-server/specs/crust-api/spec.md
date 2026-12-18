# Delta Specification: Embedded Loopback OpenAPI Server (#66)

## MODIFIED Requirements

### Requirement: Live GUI Bridge and OpenAPI Contract Parity
`crust-api` SHALL dispatch authenticated API commands onto `PaintAppState` over a bounded channel triggering `ctx.request_repaint()`, reject invalid or oversized payloads (`400`/`404`/`405`/`413`/`422`) without mutating state, return `503` when the UI bridge closes, and pass contract parity tests matching every route and schema in `openapi/crust-api.yaml`.

#### Scenario: API mutation updates live UI and contract check covers all paths
- GIVEN an active `crust-app` UI loop and `openapi/crust-api.yaml`
- WHEN a command arrives on the server or the automated OpenAPI contract suite runs
- THEN `PaintAppState` applies the edit, schedules a UI repaint immediately, rejects invalid inputs (`400`/`404`/`405`/`413`/`422`) without mutating canvas, and verifies all paths against `openapi/crust-api.yaml`
