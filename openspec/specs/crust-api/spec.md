# crust-api Specification

## Purpose

Defines Crust's embedded loopback OpenAPI 3.1 HTTP/JSON server (`crust-api`) enabling live desktop session inspection and deterministic remote control.

## Surface Parity

- Desktop GUI: embeds the `crust-api` server in `crust-app` so remote mutations drive `PaintAppState` identically to local input, trigger immediate repaints, and expose matching metadata (`About Crust`) and explicit on-demand update checking (`Check for Updates...`).
- CLI/OpenAPI/MCP: `openapi/crust-api.yaml` defines the versioned HTTP/JSON contract (`/v1/meta`, `/v1/updates/check`, and document endpoints) consumed directly by `crust-cli` live mode and indirectly by `crust-mcp`.

## Requirements

### Requirement: Loopback OpenAPI Server and Session Discovery
`crust-app` SHALL bind an ephemeral loopback HTTP/JSON server on `127.0.0.1:0`, write `$XDG_RUNTIME_DIR/crust/session.json` (mode `0600`) with `url`, `token`, and `pid`, remove it on clean shutdown, require `Authorization: Bearer <token>` on `/v1/*` routes, and serve `GET /openapi.yaml` and `GET /v1/health`.

#### Scenario: Live startup publishes loopback discovery file and enforces Bearer auth
- GIVEN a desktop `crust` session starting on a system with `$XDG_RUNTIME_DIR` set
- WHEN the embedded API server binds cleanly and receives an unauthenticated vs authenticated `GET /v1/health` request
- THEN `$XDG_RUNTIME_DIR/crust/session.json` exists with `0600` permissions containing `url`, `token`, and `pid`, unauthenticated `/v1/health` returns `401`, and valid `Bearer <token>` returns `200`

#### Scenario: Discovery file is not published through a symlinked directory
- GIVEN a Unix desktop session where `$XDG_RUNTIME_DIR/crust` is a symbolic link instead of a plain directory, or a plain directory that cannot be restricted to `0700`
- WHEN the embedded API server tries to publish `session.json`
- THEN the write is refused without changing the permissions of a link target, no discovery file is created, and the desktop app keeps running without the embedded API, while a plain `crust` directory is restricted to `0700` before the file is written

### Requirement: Versioned Canvas, Drawing, Selection, Transform, and History Endpoints
`crust-api` SHALL expose versioned routes for `/v1/state`, `/v1/canvas/png`, `/v1/canvas/{new,open,save,resize,clear}`, `/v1/draw/{stroke,shape,fill,text,eyedropper}`, `/v1/selection/{set,move,commit,cancel,cut,copy,paste,delete,crop}`, `/v1/transform`, `/v1/history/{undo,redo}`, and `/v1/view/zoom` with structured JSON payloads.

#### Scenario: Remote draw stroke and state inspection round-trip
- GIVEN an authenticated client connected to an active `crust` session
- WHEN `POST /v1/draw/stroke` applies a pencil stroke followed by `GET /v1/state` and `GET /v1/canvas/png`
- THEN both mutations succeed with JSON status responses, `GET /v1/state` reports `dirty: true`, and `GET /v1/canvas/png` returns a valid updated PNG

### Requirement: Live GUI Bridge and OpenAPI Contract Parity
`crust-api` SHALL dispatch authenticated API commands onto `PaintAppState` over a bounded channel triggering `ctx.request_repaint()`, reject invalid or oversized payloads (`400`/`404`/`405`/`413`/`422`) without mutating state, return `503` when the UI bridge closes, and pass contract parity tests matching every route and schema in `openapi/crust-api.yaml`.

#### Scenario: API mutation updates live UI and contract check covers all paths
- GIVEN an active `crust-app` UI loop and `openapi/crust-api.yaml`
- WHEN a command arrives on the server or the automated OpenAPI contract suite runs
- THEN `PaintAppState` applies the edit, schedules a UI repaint immediately, rejects invalid inputs (`400`/`404`/`405`/`413`/`422`) without mutating canvas, and verifies all paths against `openapi/crust-api.yaml`

### Requirement: Metadata and On-Demand Update Check Endpoints
`crust-api` SHALL expose `GET /v1/meta` returning build metadata (`version`, `license`, `target`, `repository_url`, `releases_url`, `wiki_url`) and `GET /v1/updates/check` performing an explicit on-demand check against GitHub `releases/latest` (never background polling) as defined in `openapi/crust-api.yaml`.

#### Scenario: Metadata and explicit update check respond cleanly over OpenAPI contract
- GIVEN an authenticated `crust-api` session matching `openapi/crust-api.yaml`
- WHEN `GET /v1/meta` or explicit `GET /v1/updates/check` is requested
- THEN `GET /v1/meta` returns `AppMetadataResponse` (`200`) and `GET /v1/updates/check` executes strictly on request to return `UpdateCheckResponse` (`200`) without automatic background polling
