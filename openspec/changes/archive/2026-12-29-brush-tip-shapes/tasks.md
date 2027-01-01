# Tasks: Brush Tip Shapes (#212)

Ordered per the repository's spec-first delivery flow:

- [x] 1. **Spec-first**: author OpenSpec proposal, design, tasks, and delta specs for `canvas-core`, `crust-api`, `crust-cli`, `crust-mcp`, and `paint-ui`; validated with `scripts/openspec validate --all --strict --no-interactive` and `scripts/check-spec-first cross-specs`.
- [x] 2. **Core + API + OpenAPI + CLI + MCP TDD** (Milestone 1 commit `3da8895`):
  - [x] Add `BrushTip`, `StrokeStyle::tip`/`with_tip`/`effective_stamp_size`, `brush_stamp_bounds`, `for_each_brush_stamp_pixel`, `draw_brush_stamp_styled`, updated `draw_line`, circular `draw_rect`/`draw_ellipse` outlines, and exact O(1) `stamp_touches_canvas` in `crust-core`.
  - [x] Add unit and exhaustive parity tests across all 5 tips, odd/even diameters `1..=9`, world-aligned `Dither` stability, `Pixel1px` size preservation, circular shape outlines, and `stroke_reaches_canvas == is_dirty()`.
  - [x] Update `openapi/crust-api.yaml`, `crust-app/src/state.rs`, `crust-app/src/api/{schema,handlers,tests}.rs`.
  - [x] Update `crust-cli/src/{cli,headless,live,tests}.rs` and `crust-mcp/src/{tools,tests}.rs`.
  - [x] Verify Milestone 1 tests, OpenSpec checks, and file line caps (`<= 1500`).
- [x] 3. **Desktop GUI TDD (`crust-app`)**:
  - [x] Add 5 brush tip selector cards (`RND`, `SQR`, `1PX`, `DMD`, `DTH`) and 10x10 bitmaps in `02 // PENCIL` / `02 // ERASER` across Sidebar and Slim Rail with WCAG AAA contrast, `>= 28x28` pt targets, and 2pt outer focus rings.
  - [x] Wire live 1:1 stamp preview (`brush_stamp_runs`) directly to `crust_core::for_each_brush_stamp_pixel`.
  - [x] Update `status_bar_summary` (preserving `Round` default string) and add unit + `egui_kittest` tests for tip selection, preview parity, `1PX` size preservation, focus rings, and circular shape outlines.
- [x] 4. **WebAssembly build & validation**: `scripts/in-container scripts/build-wasm` and `scripts/test-deploy-web` passed (`wasm32-unknown-unknown` bundle packaged in `/reports/wasm-dist`).
- [x] 5. **E2E & full gate**: verified with `scripts/in-container just gate` (`gate: PASSED, every step ran`).
- [ ] 6. **Native desktop QA**: unverified in headless container without a display server (X11/Wayland); covered by headless `egui_kittest` tests and requires host verification if visual sign-off is needed.
- [x] 7. **Docs**: updated `README.md` and cleaned up `design.md` drafting remark.
- [x] 8. **Auto-Wiki**: updated `scripts/build-wiki` (`User-Guide.md`) and `scripts/test-build-wiki`; both scripts passed.
