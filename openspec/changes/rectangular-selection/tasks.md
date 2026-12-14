# Tasks: Rectangular Selection

## 1. Core Selection Engine (`crust-core`)
- [x] Add `crates/crust-core/src/selection.rs` with `SelectionRect` and `SelectionBuffer` and re-export from `crates/crust-core/src/lib.rs`.
- [x] Implement `Canvas::copy_region`, `Canvas::clear_region`, `Canvas::blit_region`, `Canvas::crop`, and `Canvas::copy_rgba_with_selection_preview` without `unsafe` or unchecked indexing.
- [x] Add `Tool::Select` variant to `crates/crust-core/src/tools.rs`.
- [x] Write unit tests for normalization, out-of-bounds clamping, copy/clear/blit clipping, crop, and preview non-mutation.

## 2. Paint UI & State Integration (`crust-app`)
- [x] Add `ActiveSelection`, `FloatingSelection`, and `clipboard` state to `PaintAppState` in `crates/crust-app/src/state.rs`.
- [x] Implement `Tool::Select` drag-to-select, lift-and-move floating preview, commit on click-outside/tool-switch/`Enter`, and `Escape` restore.
- [x] Implement `cut_selection`, `copy_selection`, `paste_selection`, `delete_selection`, `crop_to_selection`, and shortcuts (`S`, `Ctrl+X`, `Ctrl+C`, `Ctrl+V`, `Delete`/`Backspace`, `Enter`).
- [x] Expose `Select` tool button, `Edit` menu entries, and contrasting dashed selection outline in `crates/crust-app/src/app.rs`.
- [x] Add unit and headless `egui` UI tests keeping workspace line coverage >= 90%.

## 3. Verification & OpenSpec Archive
- [x] Verify `scripts/factory-intake rectangular-selection` passes.
- [x] Verify `scripts/in-container just gate` prints `gate: PASSED, every step ran` and `cargo build --release --locked -p crust-app` succeeds.
- [ ] On handoff, archive `rectangular-selection` into `openspec/specs/` via `scripts/openspec archive rectangular-selection` and update `WI-005` status to `done`.
