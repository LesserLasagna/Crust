# Design: WCAG AAA Accessibility Mode (`#211`)

## Figma Page `08` WCAG 2.1 AAA Token Matrices

Both accessibility themes use `radius_frame: 0`, `radius_modal: 0`, and `use_corner_brackets: false`, and pair a dedicated `text_inverse` token with accent fills instead of overloading `palette.viewport`.

### `UiTheme::A11yDark` (`dark_mode: true`, `"a11y_dark"`, `"A11y Dark (AAA)"`)

| Token | Hex | Contrast vs `ground` (`#0B0D14`) | Contrast vs `panel` (`#121622`) | Contrast vs `viewport` (`#05060A`) |
| --- | --- | --- | --- | --- |
| `ground` | `#0B0D14` | — | — | — |
| `panel` | `#121622` | — | — | — |
| `viewport` | `#05060A` | — | — | — |
| `surface_hover` | `#1D2338` | — | — | — |
| `text` | `#FFFFFF` | `19.41:1` | `18.05:1` | `20.25:1` |
| `text_secondary` | `#C5CDE0` | `12.18:1` | `11.33:1` | `12.71:1` |
| `text_inverse` | `#05060A` | — (`7.40:1` on `accent_coral`, `11.76:1` on `accent_lavender`) | — | — |
| `border_violet` | `#9AA8FF` | `8.71:1` | `8.09:1` | `9.08:1` |
| `border_subtle` | `#7681A3` | `5.03:1` | `4.67:1` | `5.25:1` |
| `accent_lavender` | `#B8C2FF` | `11.28:1` | `10.48:1` | `11.76:1` |
| `accent_coral` | `#FF6B81` | `7.09:1` | `6.59:1` | `7.40:1` |
| `spark` | `#FFE66D` | `15.52:1` | `14.43:1` | `16.19:1` |
| `steel` | `#7FD4FF` | `11.80:1` | `10.97:1` | `12.31:1` |
| `status_live` | `#9EF07A` | `14.05:1` | `13.06:1` | `14.66:1` |
| `status_waiting` | `#FFB84D` | `11.29:1` | `10.50:1` | `11.78:1` |
| `status_error` | `#FF7A8A` | `7.77:1` | `7.22:1` | `8.10:1` |

### `UiTheme::A11yLight` (`dark_mode: false`, `"a11y_light"`, `"A11y Light (AAA)"`)

Three small-text tokens (`accent_coral` / `status_error`, `spark`, and `status_waiting`) are darkened slightly from Figma Page `08` (`#B00020` -> `#A3001E`, `#7A4D00` -> `#6F4600`, `#8C3D00` -> `#823800`) so every small-text token achieves strict WCAG 2.1 AAA (`>= 7.0:1`) on both `ground` (`#F5F6FA`, used by the top bar and status bar) and `panel` (`#FFFFFF`).

| Token | Hex | Contrast vs `ground` (`#F5F6FA`) | Contrast vs `panel` (`#FFFFFF`) | Contrast vs `viewport` (`#E4E7F0`) |
| --- | --- | --- | --- | --- |
| `ground` | `#F5F6FA` | — | — | — |
| `panel` | `#FFFFFF` | — | — | — |
| `viewport` | `#E4E7F0` | — | — | — |
| `surface_hover` | `#DCE1F2` | — | — | — |
| `text` | `#0B0D14` | `17.97:1` | `19.41:1` | `15.70:1` |
| `text_secondary` | `#3A4055` | `9.51:1` | `10.27:1` | `8.31:1` |
| `text_inverse` | `#FFFFFF` | — (`8.15:1` on `accent_coral`, `11.71:1` on `accent_lavender`) | — | — |
| `border_violet` | `#2D3561` | `10.84:1` | `11.71:1` | `9.47:1` |
| `border_subtle` | `#5C647D` | `5.44:1` | `5.88:1` | `4.75:1` |
| `accent_lavender` | `#2D3561` | `10.84:1` | `11.71:1` | `9.47:1` |
| `accent_coral` | `#A3001E` | `7.55:1` | `8.15:1` | `6.59:1` |
| `spark` | `#6F4600` | `7.62:1` | `8.23:1` | `6.66:1` |
| `steel` | `#004B7C` | `8.46:1` | `9.14:1` | `7.39:1` |
| `status_live` | `#1B5E20` | `7.29:1` | `7.87:1` | `6.37:1` |
| `status_waiting` | `#823800` | `7.73:1` | `8.35:1` | `6.75:1` |
| `status_error` | `#A3001E` | `7.55:1` | `8.15:1` | `6.59:1` |

## Dedicated `ThemePalette.text_inverse`

Historically `palette.viewport` doubled as both the deep canvas backdrop and dark foreground text on `palette.accent_coral` fills. In light polarity (`A11yLight`), `viewport` (`#E4E7F0`) on `accent_coral` (`#A3001E`) would degrade readability. Adding `ThemePalette.text_inverse` (`#131726` in `NocturneForge`, `#0D101A` in `DawnSignalis`, `#05060A` in `A11yDark`, `#FFFFFF` in `A11yLight`) preserves exact default rendering while guaranteeing `>= 7.40:1` (`8.15:1` in `A11yLight`) text-on-accent contrast in both AAA themes.

## Persisted Preferences & `AccessibilityConfig`

```json
"accessibility": {
  "accessible_ui_mode": false,
  "readable_sans_font": false,
  "large_targets": false,
  "strong_focus_and_reduced_flash": false
}
```

- All four fields default to `false` when omitted from v1 JSON.
- `AccessibilityConfig` (`readable_sans`, `large_targets`, `strong_focus_rings`, `reduced_flash`) is computed via `effective_accessibility()` where `accessible_ui_mode` ORs with each granular flag (`strong_focus_and_reduced_flash` drives both `strong_focus_rings` and `reduced_flash`).
- `SettingsSection::Accessibility` is added as the fifth tab in `SettingsSection::ALL`.
- Master checkbox toggling ON sets all three granular flags to `true` and switches a non-A11y `draft.theme` to `UiTheme::A11yDark`. Toggling OFF clears all three granular flags and reverts an A11y `draft.theme` back to `UiTheme::DawnSignalis`.
- Quick polarity radio buttons inside `Settings -> Accessibility` select `A11y Dark (AAA)` or `A11y Light (AAA)`.
- Live preview tracks `AppliedVisualState { theme, a11y }` in `egui::Context` temporary memory; any mismatch calls `theme::apply_visual_state`, syncs `*ui.style_mut() = (*ctx.global_style()).clone()`, and calls `ctx.request_repaint()`. `Cancel`/`Escape` discards the draft and automatically restores the saved state on the next frame.

## Offline Readable Sans Typography

When `a11y.readable_sans` is enabled:
- `apply_visual_state` sets `TextStyle`s on every style: `Small -> Proportional(12.0)`, `Body -> Proportional(14.0)`, `Button -> Proportional(14.0)`, `Monospace -> Monospace(13.0)`, `Heading -> Proportional(18.0)`.
- `theme::chrome_font_id(ctx, base_size)` returns `FontId::proportional(base_size.max(12.0))` (using `epaint`'s bundled `Ubuntu-Light` offline proportional sans font with no `"Hack"` fallback in `Proportional`). When `readable_sans` is `false`, it returns `FontId::monospace(base_size)` unchanged.
- All `mono(...)` helpers and direct `FontId::monospace(...)` / `layout_no_wrap(...)` calls across `chrome.rs`, `tool_options.rs`, `timeline.rs`, `omni_bar.rs`, `settings.rs`, and `help.rs` route through `theme::chrome_font_id`.
- Vendored `IBM Plex Sans` TTF assets remain deferred to the dedicated SIL OFL font-asset PR noted in `#209/design.md`.

## Large Pointer & Touch Targets (`>= 28×28` pt)

When `a11y.large_targets` is `true` (default themes stay completely unchanged at `18×18`, `14`-pt pip rail, `22`-pt buttons):
- `style.spacing.interact_size = vec2(40.0, 28.0)`.
- Top bar quick zoom `+`, `-`, `100%` chip, and save status button scale to `>= 28.0` pt height/width.
- Bottom bar `Quick Undo`, `Quick Redo`, and `Timeline` chip scale to `>= 28.0` pt.
- Contextual tool options scale brush `-`/`+`, `render_pip_gauge` (`height: 28.0`), `brush_drag_value` (`height: 28.0`), `Text size:` `DragValue` (`height: 28.0`), `render_brush_dot_cards` (`>= 28×28`), `render_shape_fill_toggle` (`height >= 28.0`), and `render_text_size_controls` presets (`>= 28×28`).
- `PALETTE_16` swatches become `28×28` pt in a `4×4` grid inside the `176.0` pt sidebar (`4 * 28 + 3 * 4 = 124 <= 176`), and `28×28` pt inside `SlimRailTopStrip`.
- `quiet_menu_button` and `menu_item_with_hint` ensure `height >= 28.0`.
- `timeline::collapse` button scales through `compact_icon_action_size` to `>= 28×28`.

## Static `2.0`-pt Outer Focus Rings, Reduced Flash & AccessKit Labels

- `theme::paint_focus_ring(painter, rect, palette, a11y)` draws a static `2.0`-pt outer stroke (`StrokeKind::Outside`) in `palette.spark` with `palette.radius_frame` when `a11y.strong_focus_rings` is `true`.
- Painted on `resp.has_focus()` across `allocate_styled_tile_with`, `quiet_menu_button`, `menu_item_with_hint`, `render_pip_gauge`, `render_fg_bg_stack`, `render_swatch_cell`, `timeline::paint_tile` (including when `tile.current && resp.has_focus()`), and `omni_bar::command_row`.
- `visuals.selection.stroke` stays `Stroke::new(HAIRLINE_WIDTH, palette.text_inverse)` so selected text on `accent_coral` keeps WCAG AAA contrast (`7.40:1` dark, `8.15:1` light), while focused controls paint their static `2.0`-pt outer `palette.spark` ring via `paint_focus_ring`. `visuals.text_cursor.blink = !a11y.reduced_flash`.
- `history_flash` is suppressed in both `state/timeline.rs` (when saved `effective_accessibility().reduced_flash` is `true`) and `app/timeline.rs::paint_history_flash` (when active `theme::active_a11y(ctx).reduced_flash` is `true`, covering live Settings preview).
- `PALETTE_16` swatches carry canonical 16-color names via a `Color`-keyed lookup (`palette_color_name(color)`) in `WidgetInfo::selected(Role::Button, true, is_primary, format!("{name} ({hex})"))` and tooltip; `render_fg_bg_stack` carries `WidgetInfo::labeled` naming active FG/BG hex values. Status badge and save indicator pair Icon + Shape + Word (`clean` / `modified`, `Saved` / `Unsaved` rendered visibly in AAA / readable-sans mode).
- **AccessKit platform boundary (known limitation):** `egui`/`AccessKit` metadata emitted by `crust-app` is widget-level and verified headless via `egui_kittest`. `eframe/accesskit` (and OS adapters) are not enabled in `Cargo.lock` (deferred to a dedicated dependency PR), and `eframe`'s web runner discards `accesskit_update` (browser screen-reader bridge deferred to follow-up work).
- `resize_handles.rs` uses a dual-tone contrasting stroke (`palette.text_inverse` outer + `palette.spark` dashed inner) for the preview outline instead of hardcoded `theme::SPARK` so inward previews stay visible over black, white, and spark-colored artwork in `A11yLight`.
- Selecting a non-AAA theme (`DawnSignalis` / `NocturneForge`) in `Settings -> Interface` clears `accessible_ui_mode = false`, and `validate()` / `from_json_str()` / `apply_preferences()` enforce the same invariant so `accessible_ui_mode == true` is never paired with a non-AAA theme.
