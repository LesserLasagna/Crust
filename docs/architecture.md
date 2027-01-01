# Architecture

```mermaid
flowchart LR
    User --> GUI["crust-app: Desktop GUI (egui)"]
    User --> Web["crust-app: WebAssembly (wasm32)"]
    Agent["Scripts / Agents / MCP clients"] --> MCP["crust-mcp (stdio JSON-RPC)"]
    MCP --> CLI["crust-cli (--json / --file)"]
    CLI --> API["crust-api: embedded loopback HTTP/OpenAPI 3.1"]
    API --> State["PaintAppState (state.rs): shared edits, history, dialogs"]
    GUI --> State
    Web --> State
    State --> Core["crust-core: pure Canvas, tools, history, PNG I/O"]
    CLI --> Core
    Core <--> Disk["Local PNG files / Browser File API"]
    State --> Events["Closed operation vocabulary (native only)"]
    Events --> Logs["JSON stderr, home-path scrubbing"]
    Events --> Consent{"Explicit consent + configuration"}
    Consent --> Sentry["Sentry: errors, metrics, sampled traces"]
    Consent --> Queue["Bounded analytics queue + circuit breaker"]
    Queue --> PostHog
```

`crust-core` has no GUI, OS, or telemetry dependency. `PaintAppState`
(`crates/crust-app/src/state.rs`) compiles identically for Desktop and
WebAssembly (`wasm32`), keeping interaction state and command reduction shared
so the two UI targets do not drift. Only thin adapters sit behind `#[cfg(...)]`
(`api/`/`arboard`/native FS on Desktop vs `web.rs`/`web_io.rs`/`web_clipboard.rs` in browser).
On `wasm32`, `web_clipboard.rs` bridges DOM `paste` events and async
`navigator.clipboard.read()`/`write()` (`image/png`) into `PaintAppState`'s
`WebClipboardIntent` queue, sharing `decode_bounded_clipboard_png`,
`encode_clipboard_png`, and `place_pasted_patch` with desktop while keeping
in-app fallback (`ClipboardSync::LocalOnly`) when permissions are denied or the
browser API is unavailable.

User-facing commands are defined once in the command table
(`crates/crust-app/src/state/commands.rs`): name, menu name, shortcut hint and
triggering keys. Keyboard dispatch, menu item text, the Settings shortcut
overview, the tool panel order and the Omni Bar (`Ctrl+K` / `Ctrl+Shift+P`) all
read it, so add or rebind a command there.

`crust-cli` drives both headless PNG editing (`--file` over `crust-core`) and
live Desktop sessions (`crust-api` loopback HTTP/JSON). `crust-mcp` exposes
tools, resources, and prompts over stdio and delegates strictly via direct argv
spawning to `crust-cli --json`. All three native binaries (`crust`,
`crust-cli`, `crust-mcp`), desktop and browser titles (`<document>[*] - Crust
v<version>` via `crust_core::version::format_window_title` and the `web.rs`
`set_document_title` adapter), and desktop telemetry share one compile-time
version contract via `crust_core::version::release_version()`
(`CRUST_RELEASE_TAG` with `CARGO_PKG_VERSION` fallback), mirrored into the
WebAssembly bundle's static `version.json` (`tag`, `version`, `sha`) and
staged `index.html` `<title>`.

`xtask` implements repository-policy checks and gate report generation using
only the standard library. The gate runs the workspace and tooling in the same
unified pinned container (`rust-devcontainer`) locally, in hooks, and in CI.
An optional `profiles: [e2e]` Playwright sidecar in `.devcontainer/compose.yaml`
runs `scripts/e2e-wasm-smoke.mjs` against `/reports/wasm-dist` read-only without
adding browser dependencies to the single Rust devcontainer image.

## Boundaries and contracts

- **Anti-drift seam:** Canvas dimensions, raster tools, whole-operation
  recipes and shared wire vocabulary (`crates/crust-core/src/ops.rs`:
  `StrokeTool`, `ShapeKind`, `FillMode`, `ShapeParams`, `Canvas::draw_stroke`,
  `Canvas::draw_shape`, `Canvas::place_canvas`, default palette constants, and
  `font_size_for_scale`), transforms, history limits, and PNG decoding live in
  `crust-core` and are proven via CLI TDD first. Shape previews
  (`preview_shape` / `copy_rgba_with_preview`) are typed on `ShapeKind` so
  non-shape tools cannot reach preview or commit paths.
- PNG decoding rejects malformed input before replacing the active canvas.
- UI and telemetry run independently on desktop: outbound requests stay off the
  UI thread and are gated off `wasm32`.
- Local files never enter telemetry payloads. See [privacy](../PRIVACY.md).
- Desktop embeds a loopback-only authenticated OpenAPI 3.1 server (`crust-api`,
  `$XDG_RUNTIME_DIR/crust/session.json`, written `0600` in a `0700` directory;
  `crust-cli` only auto-discovers it when both are private to the current user).
  The WebAssembly app runs strictly
  client-side with zero server storage bindings, cookies, or outbound telemetry.

See [QA](qa.md), [operations](runbooks/operations.md), and
[observability](observability.md) for executable checks and recovery.
