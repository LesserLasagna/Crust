# Tasks: Image Transformations (Rotate, Flip, Invert)

- [x] Implement `ImageTransform` and `Canvas` / `SelectionBuffer` transforms in `crates/crust-core/src/transforms.rs` (with `canvas.rs`, `selection.rs`, and `lib.rs` wiring).
- [x] Implement `PaintAppState::apply_transform` in `crates/crust-app/src/state/transforms.rs` (handling whole-canvas history and active-selection transforms) and wire `mod transforms;` in `state.rs`.
- [x] Expose all six transforms under the `Image` top menu in `crates/crust-app/src/app.rs`.
- [x] Add unit tests for odd/even rectangular canvases, `1x1` edge cases, alpha preservation, `SelectionBuffer` transforms, whole-canvas undo/redo, and active-selection transforms, plus headless GUI checks in `crates/crust-app/tests/gui.rs`.
- [x] Verify `scripts/in-container --no-fetch just gate` passes cleanly with >= 90% coverage and every `.rs` file <= 1500 lines.
