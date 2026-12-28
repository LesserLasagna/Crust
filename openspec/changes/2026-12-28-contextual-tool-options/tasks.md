# Tasks: Contextual Tool Options Panel & Workspace Layout (#210)

- [x] Author OpenSpec proposal, design, tasks, and `paint-ui` delta spec.
- [x] Extract color setters into `state/colors.rs` and add `PaintAppState::reset_colors()`.
- [x] Add `WorkspaceLayout` preference with v1 JSON fallback and wire through `SettingsDraft`, `Settings -> Interface`, and live layout preview in `app.rs`.
- [x] Add `7×7` `ActionGlyph::{Cut, Copy, Paste, ShapeOutline, ShapeFilled}` and `10×10` `brush_dot_bitmap` presets in `app/pixel_icons.rs`.
- [x] Implement `app/tool_options.rs` and update `app/chrome.rs` for `02 // <TOOL>` contextual options, `03 // COLORS` (`Reset B/W` + hex chip), and `SlimRailTopStrip` mode.
- [x] Update existing chrome/GUI tests and add unit + `egui_kittest` tests for all 9 tools, presets, layout preview, DPI safety, and `reset_colors`.
- [x] Update `scripts/build-wiki` (`User-Guide.md`) and `scripts/test-build-wiki`.
- [x] Verify `just gate`, `gui` + `gui_tool_options`, `wasm32` check/build, `test-deploy-web`, `build-wiki` + `test-build-wiki`, and OpenSpec checks.
