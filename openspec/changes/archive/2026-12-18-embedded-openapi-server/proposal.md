# Proposal: Embedded Loopback OpenAPI 3.1 Server in crust-app

## Why

GitHub issue `#66` implements the embedded `crust-api` loopback HTTP/JSON server defined in `openapi/crust-api.yaml` and `openspec/specs/crust-api/spec.md` so live `crust-app` desktop sessions can be inspected and controlled externally by `crust-cli` (`#67`), `crust-mcp` (`#68`), and automated harnesses.

## What Changes

- Add desktop-only (`#[cfg(not(target_arch = "wasm32"))]`) module tree `crates/crust-app/src/api/` (`mod.rs`, `http.rs`, `handlers.rs`) built strictly on `std::net` + existing workspace crates (`serde_json`, `uuid`, `png`, `ureq` via `crate::updates`) with zero new crate dependencies.
- Bind `127.0.0.1:0` on desktop startup (`PaintApp::new_with_ctx`), publish `$XDG_RUNTIME_DIR/crust/session.json` (`0600` on Unix) containing `url`, `token`, and `pid`, wake the UI via `ctx.request_repaint()` when queued requests arrive, and cleanly unlink `session.json` + join listener threads on drop.
- Implement every path and schema in `openapi/crust-api.yaml` (`/openapi.yaml`, `/v1/health`, `/v1/meta`, `/v1/updates/check`, `/v1/state`, `/v1/canvas/*`, `/v1/draw/*`, `/v1/selection/*`, `/v1/transform`, `/v1/history/*`, `/v1/view/zoom`) with constant-time Bearer token verification, bounded request reading, strict schema validation, and parity tests against `openapi/crust-api.yaml`.

## Cross-Spec Impact

- `crust-api`: implements the full loopback server, `session.json` lifecycle, channel-bridged `PaintAppState` mutations, and explicit error-code handling (`400`/`401`/`404`/`405`/`413`/`422`/`503`).
- `crust-cli` and `crust-mcp`: unblocks live session discovery and HTTP control specified in `openspec/specs/crust-cli/spec.md` and `openspec/specs/crust-mcp/spec.md` (runnable crates remain tracked in `#67` and `#68`).
- `paint-ui`: desktop `PaintApp` drains API bridge requests during `render_ui` and wakes immediately on `ctx.request_repaint()`, while `wasm32` remains untouched and network-isolated.

## Surface Parity

- Desktop GUI: `crust-app` embeds the loopback `crust-api` HTTP/JSON server so external API actions drive `PaintAppState` with identical tool, selection, transform, history, file I/O, and metadata behavior and immediate UI repaints.
- CLI/OpenAPI/MCP: `openapi/crust-api.yaml` serves directly from `GET /openapi.yaml` and every declared endpoint executes live against `PaintAppState`, enabling `crust-cli` (`#67`) and `crust-mcp` (`#68`).
