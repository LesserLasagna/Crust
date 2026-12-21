# Design: WebAssembly Build and Dual-Output Release

## Target Gating in `crust-app`

- `Cargo.toml` / `crates/crust-app/Cargo.toml`: separate shared crates (`crust-core`, `eframe` with `default_fonts` + `glow`, `egui`, `serde_json`, `tracing`) from native-only (`arboard`, `eframe` `x11`/`wayland`, `sentry`, `tracing-subscriber`, `ureq`, `uuid`, `egui_kittest`) and `wasm32`-only (`wasm-bindgen = "=0.2.130"`, `wasm-bindgen-futures`, `web-sys`).
- `telemetry.rs`: keep the full desktop telemetry implementation under `#[cfg(not(target_arch = "wasm32"))]` and provide an offline/no-op `record_operation` stub on `wasm32`.
- `clipboard.rs`: keep `ImageClipboard`, `NoopClipboard`, constants, and `validate_canvas_budget` cross-platform while gating `ArboardClipboard` and process/thread helpers behind `#[cfg(not(target_arch = "wasm32"))]`.
- `state.rs`: avoid calling `std::time::Instant::now()` on `wasm32` via a tiny `OpTimer` helper (`Duration::ZERO` on `wasm32`) so operations never panic under WebAssembly.
- `web.rs` + `web/index.html`: `start_crust` locates the `<canvas id="crust-canvas">` element via `web_sys`, converts cleanly via `JsCast::dyn_into::<web_sys::HtmlCanvasElement>`, and starts `eframe::WebRunner`. Zero `unsafe`, `unwrap`, or `expect`.

## Build & Dual-Output Packaging

- `scripts/build-wasm` compiles `cargo build --release --target wasm32-unknown-unknown -p crust-app --lib --locked --offline`, runs `wasm-bindgen --out-dir "$out_dir" --target web --no-typescript`, copies `web/index.html`, and asserts `index.html`, `crust_app.js`, and `crust_app_bg.wasm` are non-empty.
- `.github/workflows/release.yml` packages `crust-linux-x86_64.tar.gz` and `crust-web-wasm.tar.gz`, generates combined `SHA256SUMS` for both archives, and attaches all 3 files to every release.

## Surface Parity

- Desktop/Web GUI: `PaintApp` runs identically on native `eframe` and browser `eframe::WebRunner`; CLI/OpenAPI/MCP remain native-only.
