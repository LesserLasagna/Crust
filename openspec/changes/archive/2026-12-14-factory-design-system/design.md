# Design: Factory UI Design System

## Overview

Centralize all **Factory UI (`forge` over `nocturne`)** tokens and `egui` visual
configuration in `crates/crust-app/src/theme.rs`, keeping `app.rs` clean and
making every token and `apply_forge_theme` configuration directly unit-testable.

## Module & API Design

### `crates/crust-app/src/theme.rs`

Define `pub(crate)` constants matching `LesserLasagna/foundry/docs/design-system.md`:
- `GROUND`: `Color32::from_rgb(0x20, 0x25, 0x38)` (`#202538`)
- `PANEL`: `Color32::from_rgb(0x29, 0x2f, 0x44)` (`#292f44`)
- `VIEWPORT`: `Color32::from_rgb(0x13, 0x17, 0x26)` (`#131726`)
- `TEXT`: `Color32::from_rgb(0xe0, 0xe4, 0xef)` (`#e0e4ef`)
- `TEXT_SECONDARY`: `Color32::from_rgb(0xa6, 0xaa, 0xb9)` (`#a6aab9`)
- `BORDER_VIOLET`: `Color32::from_rgb(0x91, 0x84, 0xd9)` (`#9184d9`)
- `ACCENT_LAVENDER`: `Color32::from_rgb(0xa7, 0xa1, 0xdb)` (`#a7a1db`)
- `ACCENT_CORAL`: `Color32::from_rgb(0xfc, 0x61, 0x83)` (`#fc6183`)
- `SPARK`: `Color32::from_rgb(0xfe, 0xe4, 0x84)` (`#fee484`)
- `STEEL`: `Color32::from_rgb(0x7c, 0xab, 0xcc)` (`#7cabcc`)
- `STATUS_LIVE`: `Color32::from_rgb(0xe1, 0xe4, 0x9e)` (`#e1e49e`)
- `STATUS_WAITING`: `Color32::from_rgb(0xff, 0xa4, 0x4e)` (`#ffa44e`)
- `STATUS_ERROR`: `Color32::from_rgb(0xff, 0x7a, 0x73)` (`#ff7a73`)
- `RADIUS_FRAME: u8 = 4`, `RADIUS_MODAL: u8 = 8`, `HAIRLINE_WIDTH: f32 = 1.0`.

Provide `pub(crate) fn apply_forge_theme(ctx: &egui::Context)` and helper
`pub(crate) fn forge_visuals() -> egui::Visuals` (or `forge_style()`):
- Configure `Visuals::dark()` with:
  - `panel_fill = GROUND`, `window_fill = PANEL`, `faint_bg_color = PANEL`,
    `extreme_bg_color = VIEWPORT`.
  - `override_text_color = Some(TEXT)`.
  - `window_stroke = Stroke::new(HAIRLINE_WIDTH, BORDER_VIOLET)`,
    `window_corner_radius = CornerRadius::same(RADIUS_MODAL)`,
    `menu_corner_radius = CornerRadius::same(RADIUS_FRAME)`.
  - `window_shadow = Shadow::NONE`, `popup_shadow = Shadow::NONE`.
  - `selection.bg_fill = ACCENT_CORAL`, `selection.stroke = Stroke::new(HAIRLINE_WIDTH, TEXT)` (or high-contrast `VIEWPORT` text on `ACCENT_CORAL` selected buttons so text stays crisp and passes contrast rules!).
  - `hyperlink_color = STEEL`, `warn_fg_color = STATUS_WAITING`, `error_fg_color = STATUS_ERROR`.
  - Widget visuals (`noninteractive`, `inactive`, `hovered`, `active`, `open`):
    4px corner radius, `PANEL`/`GROUND` fills, `1px` `BORDER_VIOLET` / `ACCENT_LAVENDER` hairlines, high-contrast `TEXT` foreground.
  - Disable animation motion (`style.animation_time = 0.0`).

### `crates/crust-app/src/app.rs` & `state.rs`

- Call `theme::apply_forge_theme(&cc.egui_ctx)` during `PaintApp::new_with_ctx`
  or `ctx.set_visuals` on first `ui` pass (ensuring headless `egui::Context`
  tests also exercise `apply_forge_theme`).
- Style menu bar & status bar frames with `theme::GROUND`, left sidebar with
  `theme::PANEL` and `1px` `theme::BORDER_VIOLET` separator/hairline, section
  headers (`TOOLS`, `SIZE`, `COLORS`) in uppercase `theme::SPARK`, secondary
  hints in `theme::TEXT_SECONDARY`, active tool/selection accent in
  `theme::ACCENT_CORAL` (with dark `VIEWPORT` or `GROUND` text for crisp contrast),
  central viewport backdrop in `theme::VIEWPORT` with subtle nocturne-toned
  checkerboard, and modal error text in `theme::STATUS_ERROR`.
- Update `PaintAppState::status_bar_summary()`:
  - Format: `"{coords} · {}x{} · {} ({} px) · {:.0}% · {path_label} · {state_label}"`
    where `state_label` is `"◆ modified"` when `is_dirty()` and `"✔ clean"` when
    clean (pairing glyph + word; never color alone).
  - Update `state::tests::status_bar_and_tool_labels` and
    `save_as_save_and_open_png_modal_flows` assertions accordingly (`window_title`
    keeps `*`).

## Testing & Coverage Strategy (`>= 90%`)

- Unit tests in `theme.rs`: verify exact RGB constants for every token,
  `apply_forge_theme(&egui::Context)` fills/radii/shadows/strokes/animation_time.
- Updated `state.rs` tests for middle-dot `·` and `◆ modified` / `✔ clean`.
- Existing headless `egui` tests in `app.rs` verify rendering with the `forge`
  theme applied, keeping workspace coverage `>= 90%`.
