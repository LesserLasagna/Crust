# Delta Specification: Paint UI

## MODIFIED Requirements

### Requirement: WebAssembly Browser Entry Point
`crust-app` SHALL compile its library target (`cdylib` + `rlib`) cleanly for `wasm32-unknown-unknown` by gating native-only clipboard, telemetry, timing, and TCP dependencies behind `#[cfg(not(target_arch = "wasm32"))]`, and MUST export `start_crust` via `wasm-bindgen` paired with `web/index.html` mounting `PaintApp` onto `<canvas id="crust-canvas">`.

#### Scenario: WebAssembly library and bindgen bundle build cleanly
- GIVEN the `wasm32-unknown-unknown` target and `wasm-bindgen` installed in the devcontainer
- WHEN `scripts/build-wasm` compiles `crust-app --lib` and runs `wasm-bindgen --target web`
- THEN it outputs non-empty `index.html`, `crust_app.js`, and `crust_app_bg.wasm` files with zero warnings under `-D warnings`

#### Scenario: Browser runner mounts PaintApp onto canvas element
- GIVEN `web/index.html` containing `<canvas id="crust-canvas">`
- WHEN `start_crust("crust-canvas")` runs inside a WebAssembly-capable browser
- THEN `eframe::WebRunner` locates the canvas element and mounts `PaintApp` without requiring OS filesystem or native OS clipboard APIs
