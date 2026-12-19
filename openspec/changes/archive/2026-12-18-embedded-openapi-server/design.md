# Design: Embedded Loopback OpenAPI 3.1 Server

## Architecture

1. **Session & Lifecycle (`crates/crust-app/src/api/mod.rs`)**
   - `ApiConfig` accepts an optional explicit `session_path` (defaulting to `$XDG_RUNTIME_DIR/crust/session.json`, falling back cleanly if unset or disabled in headless tests) and an optional custom `Arc<dyn Fn() + Send + Sync>` repaint notifier (`ctx.request_repaint()` in `PaintApp::new_with_ctx`).
   - `ApiServerHandle` holds `session: SessionInfo`, optional `session_path`, `shutdown: Arc<AtomicBool>`, and `join_handle: Option<JoinHandle<()>>`.
   - On `Drop`, `ApiServerHandle` sets `shutdown = true`, unlinks `session_path` (only when owned by this handle), pokes `127.0.0.1:<port>` with a short connect to unblock `accept()`, and joins the listener thread cleanly.

2. **Bounded HTTP/1.1 Transport (`crates/crust-app/src/api/http.rs`)**
   - Pure-`std` HTTP/1.1 request reader and response writer with `5s` socket timeouts, `16 KiB` header cap, `1 MiB` body cap (`413 Payload Too Large`), `Connection: close`, constant-time `Authorization: Bearer <token>` byte comparison (`401 Unauthorized`), and structured JSON `ErrorResponse` payloads (`400`, `401`, `404`, `405`, `413`, `422`, `503`).

3. **OpenAPI Route Dispatch & `PaintAppState` Bridge (`crates/crust-app/src/api/handlers.rs`)**
   - Each HTTP connection parses/validates its route and request JSON first, then sends a typed `ApiCommand` + `mpsc::SyncSender<ApiReply>` over a bounded `mpsc::sync_channel(32)` (`ApiBridge`) and invokes the repaint waker.
   - `PaintApp::render_ui` drains `bridge.drain(&mut self.state)` at the start of every frame, running operations synchronously on `PaintAppState` and answering immediately; if the UI bridge disconnects, requests fail fast with `503 Service Unavailable`.
   - Validation rejects unknown fields (`additionalProperties: false`), invalid hex colors (`#RRGGBB` / `#RRGGBBAA`), out-of-range canvas dimensions (`1..=16384`), stroke sizes (`1..=64`), text scales (`1..=16`), zoom factors (`0.25..=16.0`), and history steps (`1..=100`) with `400`/`422` before touching state.
