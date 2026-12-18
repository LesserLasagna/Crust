# Design: Core+CLI-First Tri-Surface Delivery & Anti-Drift Seams

## Anti-Drift Architecture

1. **`crust-core` (pure domain engine):** Holds all pixel, canvas, tool, selection, transform, history, and PNG logic with zero UI or OS dependencies. Proving domain behavior in TDD through `crust-cli --file` first guarantees logic never leaks into `egui` callbacks.
2. **`PaintAppState` (`crates/crust-app/src/state.rs`):** Compiles identically for both native Desktop and `wasm32` browser targets, preventing UI state drift. Only thin adapters sit behind `#[cfg(...)]` (`api.rs`/`arboard`/native FS vs `web.rs`/`web_io.rs`/browser clipboard).
3. **Escape hatches:** Pure-UI, platform-specific, or internal changes declare an explicit justified prefix (`gui-only:`, `web-only:`, `desktop-only:`, `cli-only:`, `api-only:`, `mcp-only:`, `internal-only:`) in `## Surface Parity` rather than inventing artificial CLI flags.

## Devcontainer Strategy

- Keep **one unified Rust devcontainer** (`rust-devcontainer`): single `Cargo.lock`, single `wasm-bindgen` pin matching `Cargo.toml`, headless `egui_kittest`, and shared `target/` cache.
- Optional headless browser E2E (`profiles: [e2e]`) and fan-out 2-output release DAG are tracked separately in `#116`.

## Validator Design (`scripts/check-spec-first`)

- Add `WASM_SURFACE_RE` (`\b(?:wasm|wasm32|webassembly|browser|web)\b`).
- Add `web-only` and `desktop-only` to `PARITY_EXCEPTION_RE`.
- Parameterize `has_valid_surface_parity(body, require_wasm=False)`:
  - Active changes (`openspec/changes/<slug>/`) pass `require_wasm=True` so every new change explicitly accounts for Desktop GUI, WebAssembly, and CLI/OpenAPI/MCP (or uses an explicit exception).
  - Living specs checked by `pr-diff` keep `require_wasm=False` so legacy two-surface living specs remain compatible until touched by new changes.
