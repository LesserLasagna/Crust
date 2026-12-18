# Tasks: Interactive Canvas Resize Handles and Crop/Stretch Options

- [x] Core + CLI-first: add `ResizeMode` and `Canvas::resize_stretch` in `crates/crust-core/src/canvas.rs` (re-export in `lib.rs`) with unit tests for upscale, downscale, `1x1`, same-size no-op, zero/overflow errors, and dirty flag.
- [x] Reuse `Canvas::resize_stretch` in `crates/crust-app/src/api/handlers.rs` and `crates/crust-cli/src/headless.rs` to eliminate duplicated stretch logic; verify API and CLI tests pass.
- [x] Desktop/Wasm state: add `crates/crust-app/src/state/resize.rs` (`ResizeHandle`, `CanvasResizeDrag`, `begin/update/commit/cancel_canvas_resize`, aspect-ratio sync helpers), update `ActiveModal::ResizeCanvas` and `confirm_resize_canvas`, wire `Escape` cancellation in `cancel_selection_or_drag()`, and format preview dimensions in `status_bar_summary()`.
- [x] Desktop/Wasm UI: add `crates/crust-app/src/app/resize_handles.rs` (handles, hitboxes, cursors, dashed preview outline, `ScrollArea` margin), expose `Image -> Resize Canvas...` (keeping `Edit -> Resize...`), and add mode radio buttons and `Lock aspect ratio` checkbox to the modal body.
- [x] Add state and headless UI tests covering drag handles, clamping, no-op/undo/cancel, status bar preview, modal Crop vs Stretch, aspect-ratio lock, and modal guardrails.
- [x] Build and verify WebAssembly parity (`scripts/build-wasm`, `scripts/test-deploy-web`).
- [x] Run `scripts/in-container env GATE_KEEP_GOING=1 scripts/gate full`, `scripts/check-spec-first cross-specs`, and `scripts/openspec validate --all --strict --no-interactive`; ensure all `.rs` files remain `<= 1500` lines.
- [x] Update docs if referenced paths/commands changed and rebuild/verify wiki (`scripts/test-build-wiki`).
