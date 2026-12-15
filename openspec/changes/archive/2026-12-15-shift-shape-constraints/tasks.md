# Tasks: Shift Constraints for Shape Tools

- [x] Implement `constrain_shape_end` in `crates/crust-core/src/constrain.rs` and re-export it from `crates/crust-core/src/lib.rs`.
- [x] Add unit tests for squares in every drag quadrant, zero-delta axes, zero-length drags, 45-degree line snapping in all eight directions and near the 22.5-degree boundary, non-shape passthrough, and `i32` saturation.
- [x] Add `PaintAppState::constrain_shapes`, `set_shape_constraint`, and `shape_end` (in `crates/crust-app/src/state/constrain.rs`) and route `display_rgba()` and `end_stroke()` through `shape_end`.
- [x] Read the `Shift` modifier in `handle_viewport_pointer` (`crates/crust-app/src/app.rs`) and request a repaint when the constraint changes mid-drag.
- [x] Add state tests (preview equals commit for `Rect`, `Ellipse`, `Line`; no constraint without `Shift`; mid-drag toggle) and a headless viewport drag test holding `Shift`.
- [x] Verify `scripts/in-container just gate` passes and `scripts/openspec validate --all --strict --no-interactive` exits `0`, with every `.rs` file <= 1500 lines.
