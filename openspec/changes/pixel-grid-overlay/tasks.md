# Tasks: Pixel Grid Overlay at High Zoom

- [ ] Add `PaintAppState::show_pixel_grid`, `PIXEL_GRID_MIN_ZOOM`, `toggle_pixel_grid`, and `pixel_grid_visible` in `crates/crust-app/src/state/pixel_grid.rs`.
- [ ] Add `ShortcutCommand::TogglePixelGrid` and dispatch it in `handle_shortcut`.
- [ ] Map `Ctrl+G` to `TogglePixelGrid` in `handle_shortcuts` and add the `View -> Pixel Grid (Ctrl+G)` checkbox in `crates/crust-app/src/app.rs`.
- [ ] Add `theme::PIXEL_GRID` and paint crisp, clipped grid lines in `crates/crust-app/src/app/pixel_grid.rs`, called from `ui_viewport` when `pixel_grid_visible()` holds.
- [ ] Add state tests for the default, toggle, shortcut, modal suppression, zoom thresholds, and display-only invariants (canvas, `display_rgba()`, history, dirty flag, PNG round trip).
- [ ] Add rendering unit tests for boundary positions and clipping, a headless frame test that the grid draws only when visible, a headless `Ctrl+G` test, and a `tests/gui.rs` View menu test.
- [ ] Add the pixel grid to the native smoke path in `docs/qa.md`.
- [ ] Verify `scripts/in-container just gate` passes and `scripts/openspec validate --all --strict --no-interactive` exits `0`, with every `.rs` file <= 1500 lines.
