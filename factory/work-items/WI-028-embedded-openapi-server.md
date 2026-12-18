# Work Item WI-028: Embedded Loopback OpenAPI 3.1 HTTP/JSON Server (#66)

- **Issue:** #66 (`feat(api): embed loopback OpenAPI 3.1 HTTP/JSON server in crust-app`)
- **Stage:** `done`
- **Owner:** LesserLasagna
- **Spec:** `openspec/changes/archive/2026-12-18-embedded-openapi-server/` -> `openspec/specs/crust-api/spec.md`

## Acceptance Criteria

1. Desktop `crust-app` startup (`PaintApp::new_with_ctx`) binds an ephemeral loopback TCP listener on `127.0.0.1:0` and writes `$XDG_RUNTIME_DIR/crust/session.json` (`0600` permissions on Unix) containing `url`, `token`, and `pid`, removing it cleanly on drop/shutdown.
2. Pure-`std` HTTP/1.1 worker authenticates every `/v1/*` route with constant-time `Authorization: Bearer <token>` checking, enforces bounded headers/bodies (`400`/`401`/`404`/`405`/`413`/`422`/`503` JSON `ErrorResponse`), and serves unauthenticated `GET /openapi.yaml` and authenticated `GET /v1/health`, `GET /v1/meta`, and explicit on-demand `GET /v1/updates/check`.
3. All OpenAPI routes (`/v1/state`, `/v1/canvas/{png,new,open,save,resize,clear}`, `/v1/draw/{stroke,shape,fill,text,eyedropper}`, `/v1/selection/{set,move,commit,cancel,cut,copy,paste,delete,crop}`, `/v1/transform`, `/v1/history/{undo,redo}`, `/v1/view/zoom`) dispatch safely into `PaintAppState` over a bounded `mpsc::sync_channel` and call `ctx.request_repaint()`.
4. `wasm32` builds remain cleanly gated and free of native server dependencies, no new crates are added to `Cargo.toml`, and automated tests verify `session.json` lifecycle, auth, schema validation, live state synchronization, and 100% route parity with `openapi/crust-api.yaml`.
