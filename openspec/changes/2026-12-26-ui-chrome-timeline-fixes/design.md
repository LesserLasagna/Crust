# Design: UI Chrome, Palette Grid, Slider Rail, and Timeline Thumbnails (#208)

## Technical Decisions

1. **8×2 Palette Grid (`chrome.rs`)**: `egui::Grid::new("palette_16")` defaults `min_col_width` to `ui.spacing().interact_size.x` (`40.0`). With 8 columns and `2.0` spacing, `8 * 40 + 7 * 2 = 334pt` overflows the `176pt` (`160pt` inner) sidebar. Setting `.num_columns(8).min_col_width(18.0)` yields `8 * 18 + 7 * 2 = 158pt`, fitting all 16 swatches cleanly.
2. **Slider Track Contrast (`chrome.rs`)**: Wrapping `egui::Slider` in `ui.scope` with `ui.visuals_mut().widgets.inactive.bg_fill = theme::VIEWPORT` and `bg_stroke = theme::subtle_stroke()` gives the recessed track clear contrast against `theme::PANEL` without altering global `forge_visuals()` widget defaults.
3. **Toggle Chip Active State (`chrome.rs`)**: `compact_labeled_chip_button` computes `TileMode::Disabled` when `!enabled`, `TileMode::Selected` when `selected == Some(true)`, and `TileMode::Normal` otherwise, so `Timeline ▾` renders with `ACCENT_CORAL` fill and `VIEWPORT` text when open.
4. **Crisp Timeline Thumbnails (`timeline.rs`)**: `sync_timeline_thumbs` and `sync_current_thumb` use `egui::TextureOptions::NEAREST`. `paint_tile` accepts `checker_id: Option<egui::TextureId>` and draws the repeating `16x16` checkerboard behind `fit_rect(area, texture.resolution_vec2())`, matching `viewport.rs`.
5. **Section Header Naming (`chrome.rs`)**: `render_brush_section` uses `"STROKE"` instead of `"BRUSH"` because the section controls stroke size for `Pencil`, `Eraser`, `Line`, `Rect`, and `Ellipse`, avoiding conflict with `Tool::Pencil` (`Pencil (B)`).
