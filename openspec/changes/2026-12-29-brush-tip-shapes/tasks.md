# Tasks: Brush Tip Shapes (#212)

Ordered per the repository's spec-first delivery flow:

- [ ] 1. **Spec-first**: author OpenSpec proposal, design, tasks, and delta specs for `canvas-core`, `crust-api`, `crust-cli`, `crust-mcp`, and `paint-ui`; validate with `scripts/openspec validate --all --strict --no-interactive` and `scripts/check-spec-first cross-specs`.
- [ ] 2. **Core + API + OpenAPI + CLI + MCP TDD**:
  - [ ] Add `BrushTip`, `StrokeStyle::tip`/`with_tip`/`effective_stamp_size`, `for_each_brush_stamp_pixel`, `draw_brush_stamp_styled`, updated `draw_line`, and exact O(1) `stamp_touches_canvas` in `crust-core`.
  - [ ] Add unit and exhaustive parity tests across all 5 tips, odd/even diameters, world-aligned `Dither` stability, `Pixel1px` size preservation, and `stroke_reaches_canvas == is_dirty()`.
  - [ ] Update `openapi/crust-api.yaml`, `crust-app/src/state.rs`, `crust-app/src/api/{schema,handlers,tests}.rs`.
  - [ ] Update `crust-cli/src/{cli,headless,live,tests}.rs` and `crust-mcp/src/{tools,tests}.rs`.
  - [ ] Verify Milestone 1 tests, OpenSpec checks, and file line caps (`<= 1500`).
- [ ] 3. **Desktop GUI TDD (`crust-app`)**:
  - [ ] Add 5 brush tip selector cards (`RND`, `SQR`, `1PX`, `DMD`, `DTH`) in `02 // BRUSH` across Sidebar and Slim Rail with WCAG AAA contrast support.
  - [ ] Wire live 1:1 stamp preview to `crust_core::for_each_brush_stamp_pixel`.
  - [ ] Add GUI tests for tip selection, preview rendering, `1PX` restoring prior size, and circular shape outlines.
- [ ] 4. **WebAssembly build & validation**: run `scripts/build-wasm` and `scripts/test-deploy-web` to confirm `wasm32-unknown-unknown` parity.
- [ ] 5. **E2E & full gate**: run `scripts/in-container just gate` and confirm `gate: PASSED, every step ran`.
- [ ] 6. **Native desktop QA**: _unverified in headless container without display server (X11/Wayland); covered by headless `egui_kittest` tests and requires host verification if visual sign-off is needed._
- [ ] 7. **Docs**: update relevant documentation (`README.md` / CLI / API references) if needed.
- [ ] 8. **Auto-Wiki**: run `scripts/build-wiki` and `scripts/test-build-wiki` if user-guide docs are updated.
