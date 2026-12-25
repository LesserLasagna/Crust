# Tasks: Bound Flood-Fill Seed Stack and Validate GPU Texture Bounds (#171)

- [x] Author OpenSpec change `2026-12-24-flood-fill-texture-bounds` and update `openspec/specs/canvas-core/spec.md` and `openspec/specs/paint-ui/spec.md`.
- [x] Replace raw `flood_fill` seed `Vec` in `crates/crust-core/src/tools.rs` with bounded `SeedQueue` and lazy deduplicating `SeedBitset` (`active_words` index, no unused `remaining` counter).
- [x] Guard `PaintApp::sync_texture` in `crates/crust-app/src/app.rs` with `validate_texture_dimensions` (`max_texture_side`, `MAX_PNG_DIMENSION`) and exact RGBA byte length, rendering a wrapped viewport-centered notice on failure and suppressing hidden-canvas pointer edits while `texture_error` is active.
- [x] Add headless unit tests for pathological flood-fill patterns (checkerboard, 512x512 comb, 520x1024 sparse comb-and-stem, partial word drain) and oversized texture upload guards (narrow-canvas clipping, timeline toggle, recovery, hidden-canvas click suppression). Note: these are headless `egui` tests, not live GPU/WebGL renderer checks.
- [x] Verify WebAssembly build and deploy checks: `scripts/in-container scripts/build-wasm /tmp/crust-wasm-dist` passed (`cargo clippy --target wasm32-unknown-unknown`, release build, and `wasm-bindgen` packaging); `scripts/test-deploy-web` passed (`test-deploy-web: all passed`).
- [ ] Live native GPU (`glow`/X11/Wayland) and browser WebGL renderer smoke verification for oversized textures (not run in this headless container environment).
- [x] Verify OpenSpec validation, `scripts/check-spec-first cross-specs`, `scripts/check-spec-first pr-diff --base main --head HEAD`, and `GATE_SNAPSHOT=1 RDC_TARGET_VOLUME=crust-swarm-bounds scripts/in-container --tree "$exp" just gate`.
