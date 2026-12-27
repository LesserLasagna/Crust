# Proposal: Fix UI Chrome, Palette Grid, Slider Rail, and Timeline Thumbnails (#208)

## Why

Live inspection of Crust (`v0.1.0-main.68.g102e542`) surfaced five UI/UX regressions in `crust-app`:
1. `PALETTE_16` overflows the 176pt left sidebar because `egui::Grid` uses the default 40pt `min_col_width`, clipping columns 4–7 and 12–15.
2. The stroke size `egui::Slider` rail uses `PANEL` fill on a `PANEL` sidebar background, making the track invisible.
3. The status bar `Timeline` toggle chip forwards `selected` only to `WidgetInfo` without passing `TileMode::Selected` to `allocate_styled_tile`.
4. History timeline thumbnails load with `TextureOptions::LINEAR` and lack a checkerboard backing behind transparent canvases.
5. The sidebar size section header reads `BRUSH` while tool `B` is named `Pencil` in tooltips, the Omni Bar, and the status bar.

## What Changes

- Set `.num_columns(8)` and `.min_col_width(18.0)` on `palette_16` in `crates/crust-app/src/app/chrome.rs` so all 16 swatches render in an 8×2 grid inside the 176pt sidebar.
- Scope `widgets.inactive.bg_fill = theme::VIEWPORT` and `widgets.inactive.bg_stroke = theme::subtle_stroke()` around the stroke size `egui::Slider` in `render_brush_section` so the track rail has clear contrast against `PANEL`.
- Pass `TileMode::Selected` when `enabled && selected == Some(true)` in `compact_labeled_chip_button` so the `Timeline` toggle chip visually reflects active state.
- Load timeline snapshot and current-state textures with `TextureOptions::NEAREST` and draw the repeating checkerboard backing behind fitted thumbnail rects in `crates/crust-app/src/app/timeline.rs`.
- Rename the sidebar stroke-size section header from `BRUSH` to `STROKE` so tool `B` is consistently `Pencil` across tooltips, the Omni Bar, history tiles, and the status bar.

## Cross-Spec Impact

- `paint-ui`: adds explicit requirements for the 8×2 `PALETTE_16` grid fit, visible stroke slider track contrast, selected `Timeline` toggle chip styling, `NEAREST` + checkerboard timeline thumbnails, and `STROKE` section header naming consistency.
- `canvas-core`, `crust-cli`, `crust-api`, `crust-mcp`: unaffected (`PALETTE_16`, `Tool::Pencil`, and `History` APIs remain unchanged).
- `png-io`, `quality-gate`, `factory-pipeline`, `error-insight`, `release-observability`, `alerting`, `product-analytics`, `code-review`, `telemetry`: unaffected; the timeline checkerboard backing is display-only and does not alter saved PNG pixels, telemetry events, or CI/pipeline contracts.

## Surface Parity

- Desktop GUI: applies all five layout, contrast, texture sampling, and naming fixes in `crates/crust-app/src/app/chrome.rs` and `crates/crust-app/src/app/timeline.rs`.
- WebAssembly: shares the exact same `PaintApp` chrome and timeline rendering code on `wasm32-unknown-unknown`.
- CLI/OpenAPI/MCP: `gui-only:` interactive egui layout, slider track contrast, chip selection styling, thumbnail texture sampling, and sidebar header copy have no CLI/OpenAPI/MCP counterpart.
