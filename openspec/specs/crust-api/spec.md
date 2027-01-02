# crust-api Specification

## Purpose

Defines Crust's embedded loopback OpenAPI 3.1 HTTP/JSON server (`crust-api`) enabling live desktop session inspection and deterministic remote control.

## Surface Parity

- Desktop GUI: embeds the `crust-api` server in `crust-app` so remote mutations drive `PaintAppState` identically to local input, trigger immediate repaints, and expose matching metadata (`About Crust`) and explicit on-demand update checking (`Check for Updates...`).
- WebAssembly: browser builds run the equivalent document operations (including alpha-composited image placement, selection resizing, and aligned/outlined text rendering) locally in-browser via `PaintAppState` and `crust-core`; `api-only:` the loopback HTTP/JSON server (`127.0.0.1:0`, `session.json`, `/v1/*`) applies to native desktop builds only.
- CLI/OpenAPI/MCP: `openapi/crust-api.yaml` defines the versioned HTTP/JSON contract (`/v1/meta`, `/v1/updates/check`, and document endpoints) consumed directly by `crust-cli` live mode and indirectly by `crust-mcp`.

## Requirements

### Requirement: Canvas Image Placement Endpoint
`crust-api` SHALL expose `POST /v1/canvas/place` in `openapi/crust-api.yaml` and `crates/crust-app/src/api/` accepting `{ "path": "<file.png>", "at": { "x": 0, "y": 0 }, "commit": false }`, decoding and validating the PNG via `Canvas::load_png` and `MAX_CANVAS_RGBA_BYTES`, placing an alpha-composited floating selection (or committing immediately when `commit` is `true`), and returning structured HTTP error codes (`400`/`404`/`413`/`422`) without mutating state on failure.

#### Scenario: POST /v1/canvas/place places floating or committed image onto live canvas
- GIVEN an authenticated `crust-api` session with an active `PaintAppState`
- WHEN `POST /v1/canvas/place` is called with a valid PNG `path`, optional `at`, and `commit: false` vs `commit: true`
- THEN `commit: false` places an alpha-composited floating selection at `at` (default `(0, 0)`), `commit: true` composites and commits a single `"Place Image"` undo snapshot, and missing or oversized PNG files return `404`/`413`/`422` without mutating canvas or history

### Requirement: Selection Resize and Alpha-Aware Paste Endpoints
`crust-api` SHALL expose `POST /v1/selection/resize` (`{ "width": u32, "height": u32 }`) and extend `POST /v1/selection/paste` (`at`, optional `width`/`height`, optional `alpha`) in `openapi/crust-api.yaml` and `crates/crust-app/src/api/`, validating bounds and scaling via `SelectionBuffer::resize_stretch`.

#### Scenario: POST /v1/selection/resize and POST /v1/selection/paste resize and alpha-composite
- GIVEN an authenticated `crust-api` session with an active selection or clipboard image
- WHEN `POST /v1/selection/resize` is called with valid dimensions or `POST /v1/selection/paste` is called with `at`, `width`/`height`, and `alpha: true`
- THEN the floating selection is resized with `SelectionBuffer::resize_stretch`, `alpha: true` enables Porter-Duff `source-over` compositing, and missing selections or invalid/over-budget dimensions return `400`/`404`/`413`/`422` without mutating state

### Requirement: Aligned and Outlined Text Drawing Endpoint
`crust-api` SHALL extend `POST /v1/draw/text` in `openapi/crust-api.yaml` and `crates/crust-app/src/api/` with optional `align` (`"left" | "center" | "right"`), `outline_width` (`0..=8`), and `outline_color` (`Color`) fields, rejecting invalid values (`400`/`422`) without mutating state.

#### Scenario: POST /v1/draw/text applies alignment and outline or rejects invalid options
- GIVEN an authenticated `crust-api` session
- WHEN `POST /v1/draw/text` is called with `align: "center"`, `outline_width: 2`, and `outline_color` vs an invalid `align` or `outline_width: 9`
- THEN valid requests rasterize via `draw_text_styled` with a single `"Place text"` history entry, and invalid requests return `400`/`422` without mutating canvas or history

### Requirement: Loopback OpenAPI Server and Session Discovery
`crust-app` SHALL bind an ephemeral loopback HTTP/JSON server on `127.0.0.1:0`, write `$XDG_RUNTIME_DIR/crust/session.json` (or `/tmp/crust-runtime-<uid>/crust/session.json` on Linux when `XDG_RUNTIME_DIR` is unset, mode `0600`) with `url`, `token`, and `pid`, remove it on clean shutdown, require `Authorization: Bearer <token>` on `/v1/*` routes, and serve `GET /openapi.yaml` and `GET /v1/health`.

#### Scenario: Live startup publishes loopback discovery file and enforces Bearer auth
- GIVEN a desktop `crust` session starting on a system with `$XDG_RUNTIME_DIR` set
- WHEN the embedded API server binds cleanly and receives an unauthenticated vs authenticated `GET /v1/health` request
- THEN `$XDG_RUNTIME_DIR/crust/session.json` exists with `0600` permissions containing `url`, `token`, and `pid`, unauthenticated `/v1/health` returns `401`, and valid `Bearer <token>` returns `200`

#### Scenario: Discovery file is not published through a symlinked directory
- GIVEN a Unix desktop session where `$XDG_RUNTIME_DIR/crust` is a symbolic link instead of a plain directory, or a plain directory that cannot be restricted to `0700`
- WHEN the embedded API server tries to publish `session.json`
- THEN the write is refused without changing the permissions of a link target, no discovery file is created, and the desktop app keeps running without the embedded API, while a plain `crust` directory is restricted to `0700` before the file is written

#### Scenario: Live startup falls back to per-user runtime directory when XDG_RUNTIME_DIR is unset
- GIVEN a Linux desktop session where `XDG_RUNTIME_DIR` is unset or empty and `/proc/self` yields the current user's UID
- WHEN the embedded API server binds cleanly
- THEN `/tmp/crust-runtime-<uid>/crust/session.json` is published with `0700` directory permissions and `0600` file permissions (refusing symlinks or untrusted ownership) and removed on clean shutdown

### Requirement: Versioned Canvas, Drawing, Selection, Transform, and History Endpoints
`crust-api` SHALL expose versioned routes for `/v1/state`, `/v1/canvas/png`, `/v1/canvas/{new,open,save,resize,clear}`, `/v1/draw/{stroke,shape,fill,text,eyedropper}`, `/v1/selection/{set,move,commit,cancel,cut,copy,paste,delete,crop}`, `/v1/transform`, `/v1/history/{undo,redo}`, and `/v1/view/zoom` with structured JSON payloads.

#### Scenario: Remote draw stroke and state inspection round-trip
- GIVEN an authenticated client connected to an active `crust` session
- WHEN `POST /v1/draw/stroke` applies a pencil stroke followed by `GET /v1/state` and `GET /v1/canvas/png`
- THEN both mutations succeed with JSON status responses, `GET /v1/state` reports `dirty: true`, and `GET /v1/canvas/png` returns a valid updated PNG

### Requirement: Live GUI Bridge and OpenAPI Contract Parity
`crust-api` SHALL dispatch authenticated commands to `PaintAppState` over a bounded channel with `ctx.request_repaint()`, reject bad/oversized payloads (`400`/`404`/`405`/`413`/`422`) without mutating state, return `503` when closed, and pass YAML-derived parity tests checking `openapi/crust-api.yaml` against the `crust-core` catalogue (routes, fields, enums, bounds), `crust-cli` live encoding (except `/openapi.yaml`, `/v1/meta`), real route decoding, and a CLI round-trip.

#### Scenario: API mutation updates live UI and contract check covers all paths
- GIVEN an active `crust-app` UI loop, `crust-cli`, the shared `crust-core` operation catalogue, and `openapi/crust-api.yaml`
- WHEN a command arrives on the server or the automated OpenAPI contract suite runs
- THEN `PaintAppState` applies the edit and schedules a UI repaint immediately, invalid or oversized inputs (`400`/`404`/`405`/`413`/`422`) leave canvas state unchanged, `openapi/crust-api.yaml` matches the `crust-core` catalogue on routes, fields, enums, and bounds, every YAML operation validates against its YAML schema and decodes via the real route dispatcher, every live CLI operation encodes through `crust-cli` (excluding server-only `/openapi.yaml` and `/v1/meta`), and an in-process `crust-cli` round-trip succeeds against the real desktop server

### Requirement: Metadata and On-Demand Update Check Endpoints
`crust-api` SHALL expose `GET /v1/meta` returning build metadata (`version`, `license`, `target`, `repository_url`, `releases_url`, `wiki_url`) and `GET /v1/updates/check` performing an explicit on-demand check against GitHub `releases/latest` (never background polling) as defined in `openapi/crust-api.yaml`.

#### Scenario: Metadata and explicit update check respond cleanly over OpenAPI contract
- GIVEN an authenticated `crust-api` session matching `openapi/crust-api.yaml`
- WHEN `GET /v1/meta` or explicit `GET /v1/updates/check` is requested
- THEN `GET /v1/meta` returns `AppMetadataResponse` (`200`) and `GET /v1/updates/check` executes strictly on request to return `UpdateCheckResponse` (`200`) without automatic background polling

### Requirement: Brush Tip Selection on Stroke Endpoint
`crust-api` SHALL define `BrushTip` (`round`, `square`, `pixel_1px`, `diamond`, `dither`, default `round`) in `openapi/crust-api.yaml`, accept optional `tip` on `POST /v1/draw/stroke` (updating `PaintAppState`'s active tip and rasterizing with `draw_brush_stamp_styled`), require `brush_tip` on `GET /v1/state`, and reject unknown `tip` values without mutating state.

#### Scenario: POST /v1/draw/stroke applies requested tip and GET /v1/state reports brush_tip
- GIVEN an authenticated `crust-api` session
- WHEN `POST /v1/draw/stroke` is sent with each valid `tip` (`round`, `square`, `pixel_1px`, `diamond`, `dither`) followed by `GET /v1/state`
- THEN the stroke rasterizes using that `BrushTip`, `GET /v1/state` returns the matching `brush_tip`, and omitting `tip` defaults to `round`

#### Scenario: Invalid tip value is rejected without mutating state
- GIVEN an authenticated `crust-api` session with a clean canvas
- WHEN `POST /v1/draw/stroke` is sent with `"tip": "star"`
- THEN the request fails with a validation error (`422`) and leaves the canvas, history, and `brush_tip` unchanged

### Requirement: Shared PaintAppState Mutation Delegation
Mutating `crust-api` endpoints in `crates/crust-app/src/api/handlers.rs` SHALL validate requests and delegate every canvas, history, selection, transform, and file I/O mutation to `PaintAppState` methods shared with local UI input, without mutating `canvas`, `history`, `texture_dirty`, or `status_message` directly, so open/save telemetry and state transitions stay identical across HTTP and local flows.

#### Scenario: HTTP and local document operations produce identical state and telemetry
- GIVEN two `PaintAppState` instances initialized identically on desktop
- WHEN equivalent open, save, resize, clear, draw, text, eyedropper, selection, and transform operations run via `crust-api` HTTP handlers vs local `PaintAppState` methods
- THEN both instances end with identical canvas pixels, dimensions, dirty flags, active paths, history depth, and `Event::Open`/`Event::Save` telemetry events
