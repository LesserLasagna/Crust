//! Pixel-art / OpenCode-inspired declarative chrome sections for [`PaintApp`].

use crust_core::Tool;
use eframe::egui;

use super::PaintApp;
use super::pixel_icons::{
    ActionGlyph, BASE_CELL_POINTS, action_bitmap, bitmap_logical_size, paint_bitmap,
    paint_bitmap_with, paint_brand_mark, tool_bitmap,
};
use crate::preferences::ChromeDensity;
use crate::state::{ActiveModal, ShortcutCommand, tool_hotkey, tool_label, tool_order};
use crate::theme::{self, ThemePalette};

/// Canonical 176 pt width for `WorkspaceLayout::ContextualSidebar`.
pub(super) const SIDEBAR_WIDTH: f32 = 176.0;
/// Canonical 52 pt width for `WorkspaceLayout::SlimRailTopStrip`.
pub(super) const SLIM_RAIL_WIDTH: f32 = 52.0;

const TOOL_TILE_SIZE: egui::Vec2 = egui::vec2(49.0, 42.0);
const COMPACT_TOOL_TILE_SIZE: egui::Vec2 = egui::vec2(49.0, 34.0);
const TOOL_ICON_AREA: egui::Vec2 = egui::vec2(24.0, 22.0);
const MENU_ITEM_MIN_WIDTH: f32 = 196.0;
const MENU_HINT_GAP: f32 = 18.0;

pub(super) fn mono(
    ctx: &egui::Context,
    text: impl Into<String>,
    size: f32,
    color: egui::Color32,
) -> egui::RichText {
    egui::RichText::new(text)
        .font(theme::chrome_font_id(ctx, size))
        .color(color)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TileMode {
    Disabled,
    Normal,
    Selected,
}

fn tile_colors(
    palette: ThemePalette,
    mode: TileMode,
    resp: &egui::Response,
    rest_border: Option<egui::Color32>,
    active_fg: Option<egui::Color32>,
) -> (egui::Color32, egui::Stroke, egui::Color32) {
    let enabled = mode != TileMode::Disabled;
    let selected = mode == TileMode::Selected;
    let fill = if selected {
        palette.accent_coral
    } else if enabled && resp.hovered() {
        palette.panel
    } else {
        palette.ground
    };
    let stroke = if resp.has_focus() {
        egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.spark)
    } else if selected {
        egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.accent_coral)
    } else if enabled && resp.hovered() {
        egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.accent_lavender)
    } else {
        rest_border.map_or_else(
            || palette.subtle_stroke(),
            |color| egui::Stroke::new(theme::HAIRLINE_WIDTH, color),
        )
    };
    let fg = if !enabled {
        palette.border_subtle
    } else if selected {
        palette.text_inverse
    } else {
        active_fg.unwrap_or(palette.text)
    };
    (fill, stroke, fg)
}

pub(super) fn section_header_row(ui: &mut egui::Ui, title: &str, right_badge: &str) -> egui::Id {
    let ctx = ui.ctx().clone();
    let palette = theme::active_palette(&ctx);
    ui.horizontal(|ui| {
        let id = ui.label(mono(&ctx, title, 11.0, palette.spark).strong()).id;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(mono(&ctx, right_badge, 10.5, palette.text_secondary));
        });
        id
    })
    .inner
}

/// Returns the scroll-content margin (pt) needed to keep outer focus rings unclipped.
pub(super) fn focus_scroll_pad(ctx: &egui::Context) -> i8 {
    if theme::active_a11y(ctx).strong_focus_and_reduced_flash {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "FOCUS_SCROLL_CLEARANCE is a small positive integer (3.0)"
        )]
        {
            theme::FOCUS_SCROLL_CLEARANCE as i8
        }
    } else {
        0
    }
}

/// Returns the scroll-area content margin needed to keep outer focus rings unclipped.
pub(super) fn focus_scroll_margin(ctx: &egui::Context) -> egui::Margin {
    let pad = focus_scroll_pad(ctx);
    if pad > 0 {
        egui::Margin::same(pad)
    } else {
        egui::Margin::ZERO
    }
}

/// Paints a static `2.0`-pt outer focus ring on `resp` when it holds keyboard focus.
pub(super) fn decorate_focus_ring(ui: &egui::Ui, resp: egui::Response) -> egui::Response {
    if resp.has_focus() {
        let palette = theme::active_palette(ui.ctx());
        let a11y = theme::active_a11y(ui.ctx());
        theme::paint_focus_ring(ui.painter(), resp.rect, palette, a11y);
    }
    resp
}

/// Adds `edit` and paints a static `2.0`-pt outer focus ring when it holds keyboard focus.
pub(super) fn add_focus_ring_text_edit(
    ui: &mut egui::Ui,
    edit: egui::TextEdit<'_>,
) -> egui::Response {
    let resp = ui.add(edit);
    decorate_focus_ring(ui, resp)
}

/// Scrolls `resp` (expanded by `FOCUS_SCROLL_CLEARANCE` so outer focus rings remain unclipped)
/// into view on focus gain without overriding manual scrolling while focus stays put.
pub(super) fn reveal_on_focus_gain(ui: &egui::Ui, resp: &egui::Response) {
    let focus_key = resp.id.with("crust_was_focused");
    let was_focused = ui.data(|d| d.get_temp::<bool>(focus_key)).unwrap_or(false);
    let has_focus = resp.has_focus();
    if has_focus && !was_focused {
        ui.scroll_to_rect(resp.rect.expand(theme::FOCUS_SCROLL_CLEARANCE), None);
    }
    ui.data_mut(|d| d.insert_temp(focus_key, has_focus));
}

fn allocate_styled_tile_with(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    mode: TileMode,
    rest_border: Option<egui::Color32>,
    active_fg: Option<egui::Color32>,
) -> (egui::Rect, egui::Response, egui::Color32) {
    let palette = theme::active_palette(ui.ctx());
    let a11y = theme::active_a11y(ui.ctx());
    let sense = if mode == TileMode::Disabled {
        egui::Sense::hover()
    } else {
        egui::Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let (fill, stroke, fg) = tile_colors(palette, mode, &resp, rest_border, active_fg);
    ui.painter().rect(
        rect,
        palette.radius_frame,
        fill,
        stroke,
        egui::StrokeKind::Inside,
    );
    if mode != TileMode::Disabled && resp.has_focus() {
        theme::paint_focus_ring(ui.painter(), rect, palette, a11y);
    }
    if mode != TileMode::Disabled {
        reveal_on_focus_gain(ui, &resp);
    }
    (rect, resp, fg)
}

pub(super) fn allocate_styled_tile(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    mode: TileMode,
) -> (egui::Rect, egui::Response, egui::Color32) {
    allocate_styled_tile_with(ui, size, mode, None, None)
}

pub(super) const fn tile_mode_from_enabled(enabled: bool) -> TileMode {
    if enabled {
        TileMode::Normal
    } else {
        TileMode::Disabled
    }
}

pub(super) const fn tile_mode_from_selected(selected: bool) -> TileMode {
    if selected {
        TileMode::Selected
    } else {
        TileMode::Normal
    }
}

#[derive(Clone, Copy)]
struct CompactIconSpec<'a> {
    size: egui::Vec2,
    glyph: ActionGlyph,
    enabled: bool,
    a11y_label: &'a str,
    tooltip: &'a str,
    rest_border: Option<egui::Color32>,
    active_fg: Option<egui::Color32>,
}

/// Returns the logical button size needed so a `24×22` icon action button (or `28×28` under
/// `large_targets`) encloses its bitmap at sub-1x DPI as well as `>= 1x`.
pub(super) fn compact_icon_action_size(painter: &egui::Painter, glyph: ActionGlyph) -> egui::Vec2 {
    let icon = bitmap_logical_size(painter, &action_bitmap(glyph), BASE_CELL_POINTS);
    let large = theme::active_a11y(painter.ctx()).large_targets;
    let min_w = if large { theme::LARGE_TARGET_MIN } else { 24.0 };
    let min_h = if large { theme::LARGE_TARGET_MIN } else { 22.0 };
    egui::vec2((icon.x + 6.0).max(min_w), (icon.y + 4.0).max(min_h))
}

fn compact_icon_button(ui: &mut egui::Ui, spec: CompactIconSpec<'_>) -> egui::Response {
    let icon = bitmap_logical_size(ui.painter(), &action_bitmap(spec.glyph), BASE_CELL_POINTS);
    let size = egui::vec2(spec.size.x.max(icon.x + 4.0), spec.size.y.max(icon.y + 4.0));
    let (rect, resp, fg) = allocate_styled_tile_with(
        ui,
        size,
        tile_mode_from_enabled(spec.enabled),
        spec.rest_border,
        spec.active_fg,
    );
    paint_bitmap(ui.painter(), rect, &action_bitmap(spec.glyph), fg);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, spec.enabled, spec.a11y_label)
    });
    resp.on_hover_text(spec.tooltip)
}

/// Renders a pixel-icon action button (`24×22` at `>= 1x` DPI, grown below `1x` to enclose its
/// snapped bitmap) with accessible label and tooltip.
pub(super) fn compact_icon_action_button(
    ui: &mut egui::Ui,
    glyph: ActionGlyph,
    enabled: bool,
    a11y_label: &str,
    tooltip: &str,
) -> egui::Response {
    compact_icon_button(
        ui,
        CompactIconSpec {
            size: compact_icon_action_size(ui.painter(), glyph),
            glyph,
            enabled,
            a11y_label,
            tooltip,
            rest_border: None,
            active_fg: None,
        },
    )
}

/// Renders a quiet borderless top menu bar trigger that highlights only on hover or open.
pub(super) fn quiet_menu_button(
    ui: &mut egui::Ui,
    label: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let active_theme = theme::active_theme(ui.ctx());
    let palette = theme::palette_for(active_theme);
    let a11y = theme::active_a11y(ui.ctx());
    let popup_key = ui.scope_id().with(("crust_menu_popup_id", label));
    let bottom_key = ui.scope_id().with(("crust_menu_bottom_y", label));
    let is_open = ui
        .data(|d| d.get_temp::<egui::Id>(popup_key))
        .is_some_and(|popup_id| egui::Popup::is_id_open(ui.ctx(), popup_id));
    let trigger_bottom = ui
        .data(|d| d.get_temp::<f32>(bottom_key))
        .unwrap_or_else(|| ui.cursor().min.y + 24.0);
    let max_popup_h = (ui.ctx().content_rect().max.y - trigger_bottom - 24.0).max(48.0);
    let (resp, _) = ui
        .scope(|ui| {
            let visuals = &mut ui.style_mut().visuals;
            visuals.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
            visuals.widgets.inactive.bg_fill = egui::Color32::TRANSPARENT;
            visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
            visuals.widgets.inactive.fg_stroke =
                egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.text);
            visuals.widgets.hovered.weak_bg_fill = palette.surface_hover;
            visuals.widgets.hovered.bg_fill = palette.surface_hover;
            visuals.widgets.hovered.bg_stroke =
                egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.accent_lavender);
            visuals.widgets.hovered.fg_stroke =
                egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.text);
            visuals.widgets.open.weak_bg_fill = palette.surface_hover;
            visuals.widgets.open.bg_fill = palette.surface_hover;
            visuals.widgets.open.bg_stroke =
                egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.accent_lavender);
            visuals.widgets.open.fg_stroke = egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.text);
            let mut button = egui::Button::new(egui::RichText::new(label).color(palette.text))
                .corner_radius(palette.radius_frame);
            if a11y.large_targets {
                button =
                    button.min_size(egui::vec2(theme::LARGE_TARGET_MIN, theme::LARGE_TARGET_MIN));
            }
            if is_open {
                button = button.fill(palette.surface_hover).stroke(egui::Stroke::new(
                    theme::HAIRLINE_WIDTH,
                    palette.accent_lavender,
                ));
            }
            egui::containers::menu::MenuButton::from_button(button)
                .config(
                    egui::containers::menu::MenuConfig::new()
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .style(move |s: &mut egui::Style| theme::menu_style_for(active_theme, s)),
                )
                .ui(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt(("crust_menu_scroll", label))
                        .max_height(max_popup_h)
                        .auto_shrink([true, true])
                        .content_margin(focus_scroll_margin(ui.ctx()))
                        .animated(false)
                        .show(ui, add_contents);
                })
        })
        .inner;
    if resp.has_focus() {
        theme::paint_focus_ring(ui.painter(), resp.rect, palette, a11y);
    }
    let popup_id = egui::Popup::default_response_id(&resp);
    ui.data_mut(|d| {
        d.insert_temp(popup_key, popup_id);
        d.insert_temp(bottom_key, resp.rect.max.y);
    });
}

fn paint_menu_checkbox(
    painter: &egui::Painter,
    text_x: f32,
    center_y: f32,
    box_side: f32,
    is_checked: bool,
    palette: ThemePalette,
) {
    let box_rect = egui::Rect::from_center_size(
        egui::pos2(box_side.mul_add(0.5, text_x), center_y),
        egui::vec2(box_side, box_side),
    );
    painter.rect(
        box_rect,
        palette.radius_frame,
        palette.viewport,
        egui::Stroke::new(
            theme::HAIRLINE_WIDTH,
            if is_checked {
                palette.accent_coral
            } else {
                palette.border_violet
            },
        ),
        egui::StrokeKind::Inside,
    );
    if is_checked {
        paint_bitmap_with(
            painter,
            box_rect.shrink(1.0),
            &action_bitmap(ActionGlyph::Saved),
            1.0,
            palette.accent_coral,
            None,
        );
    }
}

fn menu_item_colors(palette: ThemePalette, enabled: bool) -> (egui::Color32, egui::Color32) {
    if enabled {
        (palette.text, palette.steel)
    } else {
        (
            palette.text_secondary.gamma_multiply(0.55),
            palette.steel.gamma_multiply(0.45),
        )
    }
}

fn announce_menu_item(
    ui: &egui::Ui,
    resp: &egui::Response,
    enabled: bool,
    checked: Option<bool>,
    a11y: &str,
) {
    reveal_on_focus_gain(ui, resp);
    let effective_checked = checked.map(|was_checked| {
        if resp.clicked() {
            !was_checked
        } else {
            was_checked
        }
    });
    resp.widget_info(|| {
        effective_checked.map_or_else(
            || egui::WidgetInfo::labeled(egui::Role::Button, enabled, a11y),
            |is_checked| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, is_checked, a11y)
            },
        )
    });
}

/// Renders one dropdown menu item with optional checkbox state and a right-aligned
/// `steel` monospace shortcut hint matching Omni Bar styling.
pub(super) fn menu_item_with_hint(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    enabled: bool,
    checked: Option<bool>,
) -> egui::Response {
    let a11y_label = if hint.is_empty() {
        label.to_owned()
    } else {
        format!("{label} ({hint})")
    };
    let palette = theme::active_palette(ui.ctx());
    let a11y = theme::active_a11y(ui.ctx());
    let (text_color, hint_color) = menu_item_colors(palette, enabled);
    let label_galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(13.0),
        text_color,
    );
    let hint_galley = ui.painter().layout_no_wrap(
        hint.to_owned(),
        theme::chrome_font_id(ui.ctx(), 10.5),
        hint_color,
    );
    let check_icon = bitmap_logical_size(ui.painter(), &action_bitmap(ActionGlyph::Saved), 1.0);
    let check_box_side = (check_icon.x.max(check_icon.y) + 2.0).max(12.0);
    let check_reserve = if checked.is_some() {
        check_box_side + 6.0
    } else {
        0.0
    };
    let hint_reserve = if hint.is_empty() {
        0.0
    } else {
        MENU_HINT_GAP + hint_galley.size().x
    };
    let content_w =
        (check_reserve + label_galley.size().x + hint_reserve + 16.0).max(MENU_ITEM_MIN_WIDTH);
    let desired_w = if ui.is_sizing_pass() {
        content_w
    } else {
        content_w.max(ui.available_width())
    };
    let min_check_h = if checked.is_some() {
        check_box_side + 4.0
    } else {
        0.0
    };
    let min_h = if a11y.large_targets {
        theme::LARGE_TARGET_MIN
    } else {
        22.0
    };
    let height = ui.spacing().interact_size.y.max(min_h).max(min_check_h);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(desired_w, height), sense);
    if enabled && (resp.hovered() || resp.has_focus()) {
        ui.painter().rect(
            rect,
            palette.radius_frame,
            palette.surface_hover,
            egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.accent_lavender),
            egui::StrokeKind::Inside,
        );
    }
    if enabled && resp.has_focus() {
        theme::paint_focus_ring(ui.painter(), rect, palette, a11y);
    }
    let mut text_x = rect.min.x + 8.0;
    if let Some(is_checked) = checked {
        paint_menu_checkbox(
            ui.painter(),
            text_x,
            rect.center().y,
            check_box_side,
            is_checked,
            palette,
        );
        text_x += check_reserve;
    }
    ui.painter().galley(
        egui::pos2(text_x, label_galley.size().y.mul_add(-0.5, rect.center().y)),
        label_galley,
        text_color,
    );
    if !hint.is_empty() {
        let hint_x = rect.max.x - 8.0 - hint_galley.size().x;
        ui.painter().galley(
            egui::pos2(hint_x, hint_galley.size().y.mul_add(-0.5, rect.center().y)),
            hint_galley,
            hint_color,
        );
    }
    announce_menu_item(ui, &resp, enabled, checked, a11y_label.as_str());
    resp
}

pub(super) fn compact_labeled_chip_button(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    enabled: bool,
    selected: Option<bool>,
    text: &str,
    a11y_label: &str,
    tooltip: &str,
) -> egui::Response {
    let mode = if enabled {
        tile_mode_from_selected(selected == Some(true))
    } else {
        TileMode::Disabled
    };
    let (rect, resp, fg) = allocate_styled_tile(ui, size, mode);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        theme::chrome_font_id(ui.ctx(), 11.0),
        fg,
    );
    resp.widget_info(|| {
        selected.map_or_else(
            || egui::WidgetInfo::labeled(egui::Role::Button, enabled, a11y_label),
            |is_selected| {
                egui::WidgetInfo::selected(egui::Role::Button, enabled, is_selected, a11y_label)
            },
        )
    });
    resp.on_hover_text(tooltip)
}

fn compact_text_chip_button(
    ui: &mut egui::Ui,
    width: f32,
    enabled: bool,
    label: &str,
    tooltip: &str,
) -> egui::Response {
    let h = if theme::active_a11y(ui.ctx()).large_targets {
        theme::LARGE_TARGET_MIN
    } else {
        22.0
    };
    compact_labeled_chip_button(
        ui,
        egui::vec2(width.max(h), h),
        enabled,
        None,
        label,
        label,
        tooltip,
    )
}

#[derive(Clone, Copy)]
struct ToolTileSpec {
    tool: Tool,
    selected: bool,
    show_shortcut_hints: bool,
    tile_size: egui::Vec2,
    bracket_arm: f32,
    draw_hotkey: bool,
}

fn render_tool_tile_common(
    ui: &mut egui::Ui,
    spec: ToolTileSpec,
    icon_rect_for: impl FnOnce(egui::Rect) -> egui::Rect,
) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let bitmap = tool_bitmap(spec.tool);
    let (rect, resp, fg_color) =
        allocate_styled_tile(ui, spec.tile_size, tile_mode_from_selected(spec.selected));
    if spec.selected && palette.use_corner_brackets {
        theme::paint_corner_brackets(
            ui.painter(),
            rect.shrink(1.0),
            spec.bracket_arm,
            palette.text_inverse,
        );
    }
    paint_bitmap(ui.painter(), icon_rect_for(rect), &bitmap, fg_color);
    if spec.draw_hotkey && spec.show_shortcut_hints {
        let key_color = if spec.selected {
            palette.text_inverse
        } else {
            palette.text_secondary
        };
        ui.painter().text(
            egui::pos2(rect.max.x - 4.0, rect.max.y - 3.0),
            egui::Align2::RIGHT_BOTTOM,
            tool_hotkey(spec.tool),
            theme::chrome_font_id(ui.ctx(), 9.5),
            key_color,
        );
    }
    let label = tool_label(spec.tool);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, spec.selected, label));
    if spec.show_shortcut_hints {
        resp.on_hover_text(format!("{label} ({})", tool_hotkey(spec.tool)))
    } else {
        resp.on_hover_text(label)
    }
}

fn paint_tool_tile(
    ui: &mut egui::Ui,
    tool: Tool,
    selected: bool,
    compact: bool,
    show_shortcut_hints: bool,
) -> egui::Response {
    let bitmap = tool_bitmap(tool);
    let icon = bitmap_logical_size(ui.painter(), &bitmap, BASE_CELL_POINTS);
    let icon_area = egui::vec2(TOOL_ICON_AREA.x.max(icon.x), TOOL_ICON_AREA.y.max(icon.y));
    let base_tile = if compact {
        COMPACT_TOOL_TILE_SIZE
    } else {
        TOOL_TILE_SIZE
    };
    let hint_pad = if show_shortcut_hints { 14.0 } else { 4.0 };
    let tile_size = egui::vec2(
        base_tile.x.max(icon_area.x + 8.0),
        if icon.y > TOOL_ICON_AREA.y {
            base_tile.y.max(icon_area.y + hint_pad)
        } else {
            base_tile.y
        },
    );
    let y_offset = if show_shortcut_hints { -3.0 } else { 0.0 };
    render_tool_tile_common(
        ui,
        ToolTileSpec {
            tool,
            selected,
            show_shortcut_hints,
            tile_size,
            bracket_arm: 5.0,
            draw_hotkey: true,
        },
        |rect| {
            egui::Rect::from_center_size(
                egui::pos2(rect.center().x, rect.center().y + y_offset),
                icon_area,
            )
        },
    )
}

fn paint_slim_tool_tile(
    ui: &mut egui::Ui,
    tool: Tool,
    selected: bool,
    show_shortcut_hints: bool,
) -> egui::Response {
    let bitmap = tool_bitmap(tool);
    let icon = bitmap_logical_size(ui.painter(), &bitmap, BASE_CELL_POINTS);
    let tile_size = egui::vec2(36.0_f32.max(icon.x + 8.0), 36.0_f32.max(icon.y + 8.0));
    render_tool_tile_common(
        ui,
        ToolTileSpec {
            tool,
            selected,
            show_shortcut_hints,
            tile_size,
            bracket_arm: 4.0,
            draw_hotkey: false,
        },
        |rect| egui::Rect::from_center_size(rect.center(), icon),
    )
}

fn draw_panel_divider(ui: &egui::Ui, a: egui::Pos2, b: egui::Pos2) {
    let palette = theme::active_palette(ui.ctx());
    ui.painter().line_segment([a, b], palette.subtle_stroke());
}

enum QuickAction {
    None,
    ZoomIn,
    ZoomOut,
    ResetZoom,
}

fn render_quick_actions_ui(
    ui: &mut egui::Ui,
    zoom_label: &str,
    controls_enabled: bool,
) -> QuickAction {
    let side = if theme::active_a11y(ui.ctx()).large_targets {
        theme::LARGE_TARGET_MIN
    } else {
        22.0
    };
    let zoom_btn_size = egui::vec2(side, side);
    let plus = compact_icon_button(
        ui,
        CompactIconSpec {
            size: zoom_btn_size,
            glyph: ActionGlyph::Plus,
            enabled: controls_enabled,
            a11y_label: "+",
            tooltip: "Zoom In (Ctrl+=)",
            rest_border: None,
            active_fg: None,
        },
    )
    .clicked();
    let reset = compact_text_chip_button(
        ui,
        if theme::active_a11y(ui.ctx()).large_targets {
            52.0
        } else {
            46.0
        },
        controls_enabled,
        zoom_label,
        "Reset Zoom 100% (Ctrl+0)",
    )
    .clicked();
    let minus = compact_icon_button(
        ui,
        CompactIconSpec {
            size: zoom_btn_size,
            glyph: ActionGlyph::Minus,
            enabled: controls_enabled,
            a11y_label: "-",
            tooltip: "Zoom Out (Ctrl+-)",
            rest_border: None,
            active_fg: None,
        },
    )
    .clicked();

    [
        (plus, QuickAction::ZoomIn),
        (reset, QuickAction::ResetZoom),
        (minus, QuickAction::ZoomOut),
    ]
    .into_iter()
    .find_map(|(clicked, act)| clicked.then_some(act))
    .unwrap_or(QuickAction::None)
}

fn render_history_actions_ui(
    ui: &mut egui::Ui,
    can_undo: bool,
    can_redo: bool,
    controls_enabled: bool,
) -> Option<ShortcutCommand> {
    // Rendered inside a right-to-left slot, so Redo precedes Undo to read [Undo] [Redo] left-to-right.
    let redo = compact_icon_action_button(
        ui,
        ActionGlyph::Redo,
        controls_enabled && can_redo,
        "Quick Redo",
        "Redo (Ctrl+Y)",
    )
    .clicked();
    let undo = compact_icon_action_button(
        ui,
        ActionGlyph::Undo,
        controls_enabled && can_undo,
        "Quick Undo",
        "Undo (Ctrl+Z)",
    )
    .clicked();

    [(redo, ShortcutCommand::Redo), (undo, ShortcutCommand::Undo)]
        .into_iter()
        .find_map(|(clicked, cmd)| clicked.then_some(cmd))
}

fn show_save_status_word(ctx: &egui::Context) -> bool {
    let a11y = theme::active_a11y(ctx);
    a11y.readable_sans || a11y.strong_focus_and_reduced_flash || theme::active_theme(ctx).is_a11y()
}

fn compact_save_status_button(
    ui: &mut egui::Ui,
    dirty: bool,
    has_active_path: bool,
    controls_enabled: bool,
) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let a11y = theme::active_a11y(ui.ctx());
    let show_word = show_save_status_word(ui.ctx());
    let (glyph, word, a11y_label, tooltip, rest_border, active_fg) = if dirty {
        (
            ActionGlyph::Save,
            "Unsaved",
            "Save (unsaved)",
            "Unsaved changes — click to save (Ctrl+S)",
            Some(palette.status_waiting),
            palette.status_waiting,
        )
    } else if has_active_path {
        (
            ActionGlyph::Saved,
            "Saved",
            "Saved",
            "Saved — click to save (Ctrl+S)",
            None,
            palette.status_live,
        )
    } else {
        (
            ActionGlyph::Saved,
            "Saved",
            "Saved",
            "No changes yet — click to save (Ctrl+S)",
            None,
            palette.status_live,
        )
    };
    if show_word {
        let icon = bitmap_logical_size(ui.painter(), &action_bitmap(glyph), BASE_CELL_POINTS);
        let font = theme::chrome_font_id(ui.ctx(), 11.0);
        let galley = ui
            .painter()
            .layout_no_wrap(word.to_owned(), font, active_fg);
        let gap = 4.0;
        let min_h = if a11y.large_targets {
            theme::LARGE_TARGET_MIN
        } else {
            22.0
        };
        let size = egui::vec2(
            icon.x + gap + galley.size().x + 10.0,
            icon.y.max(galley.size().y).max(min_h - 4.0) + 4.0,
        );
        let (rect, resp, fg) = allocate_styled_tile_with(
            ui,
            size,
            tile_mode_from_enabled(controls_enabled),
            rest_border,
            Some(active_fg),
        );
        let start_x = rect.min.x + 5.0;
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(icon.x.mul_add(0.5, start_x), rect.center().y),
            icon,
        );
        paint_bitmap(ui.painter(), icon_rect, &action_bitmap(glyph), fg);
        ui.painter().galley(
            egui::pos2(
                start_x + icon.x + gap,
                galley.size().y.mul_add(-0.5, rect.center().y),
            ),
            galley,
            fg,
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, controls_enabled, a11y_label)
        });
        let resp = resp.on_hover_text(tooltip);
        return controls_enabled && resp.clicked();
    }
    let save_size = if a11y.large_targets {
        egui::vec2(theme::LARGE_TARGET_MIN, theme::LARGE_TARGET_MIN)
    } else {
        egui::vec2(22.0, 20.0)
    };
    let resp = compact_icon_button(
        ui,
        CompactIconSpec {
            size: save_size,
            glyph,
            enabled: controls_enabled,
            a11y_label,
            tooltip,
            rest_border,
            active_fg: Some(active_fg),
        },
    );
    controls_enabled && resp.clicked()
}

impl PaintApp {
    /// Renders the top OpenCode-style menu bar, document status chip, and quick controls.
    pub(super) fn render_top_bar(&mut self, ui: &mut egui::Ui) {
        let palette = theme::active_palette(ui.ctx());
        let mut quick = QuickAction::None;
        let mut save_clicked = false;
        let zoom_label = self.state.zoom_percent_label();
        let modal_open = self.state.modal != ActiveModal::None;
        let resp = egui::Panel::top("menu_bar")
            .show_separator_line(false)
            .frame(palette.ground_panel_frame())
            .show(ui, |ui| {
                egui::Sides::new().show(
                    ui,
                    |ui| {
                        let (logo_rect, _) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        paint_brand_mark(ui.painter(), logo_rect);
                        ui.label(mono(ui.ctx(), "CRUST", 12.0, palette.spark).strong());
                        ui.separator();

                        ui.add_enabled_ui(!modal_open, |ui| {
                            self.ui_file_menu(ui);
                            self.ui_edit_menu(ui);
                            self.ui_image_menu(ui);
                            self.ui_view_menu(ui);
                            self.ui_help_menu(ui);
                        });

                        ui.separator();
                        save_clicked = self.render_doc_chip(ui, !modal_open);
                    },
                    |ui| {
                        quick = render_quick_actions_ui(ui, &zoom_label, !modal_open);
                    },
                );
            })
            .response;
        if !modal_open {
            if save_clicked {
                self.trigger_save();
            }
            match quick {
                QuickAction::None => {}
                QuickAction::ZoomIn => self.state.zoom_in(),
                QuickAction::ZoomOut => self.state.zoom_out(),
                QuickAction::ResetZoom => self.state.reset_zoom(),
            }
        }
        draw_panel_divider(ui, resp.rect.left_bottom(), resp.rect.right_bottom());
    }

    fn render_doc_chip(&self, ui: &mut egui::Ui, controls_enabled: bool) -> bool {
        let palette = theme::active_palette(ui.ctx());
        let name = self.state.document_name();
        let w = self.state.canvas.width();
        let h = self.state.canvas.height();
        let show_word = show_save_status_word(ui.ctx());
        let reserve = if show_word { 215.0 } else { 155.0 };
        let max_title_w = (ui.available_width() - reserve).max(48.0);
        egui::Frame::new()
            .fill(palette.panel)
            .stroke(palette.subtle_stroke())
            .corner_radius(egui::CornerRadius::same(palette.radius_frame))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.scope(|ui| {
                        ui.set_max_width(max_title_w);
                        ui.add(
                            egui::Label::new(mono(
                                ui.ctx(),
                                format!("{name} · {w}×{h}"),
                                11.0,
                                palette.text_secondary,
                            ))
                            .truncate(),
                        );
                    });
                    let dirty = self.state.canvas.is_dirty();
                    let has_active_path = self.state.active_path.is_some();
                    compact_save_status_button(ui, dirty, has_active_path, controls_enabled)
                })
                .inner
            })
            .inner
    }

    /// Renders the left pixel-art tool grid, contextual options section, and colors section.
    pub(super) fn render_left_sidebar(&mut self, ui: &mut egui::Ui) {
        let palette = theme::active_palette(ui.ctx());
        let compact = self.state.preferences.chrome_density == ChromeDensity::Compact;
        let section_gap = if compact { 3.0 } else { 6.0 };
        let modal_open = self.state.modal != ActiveModal::None;
        let resp = egui::Panel::left("tool_panel")
            .show_separator_line(false)
            .resizable(false)
            .exact_size(SIDEBAR_WIDTH)
            .frame(palette.side_panel_frame())
            .show(ui, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("contextual_sidebar_scroll")
                        .auto_shrink([false, false])
                        .content_margin(focus_scroll_margin(ui.ctx()))
                        .animated(false)
                        .show(ui, |ui| {
                            self.render_tools_grid(ui);
                            ui.add_space(section_gap);
                            ui.separator();
                            self.render_tool_options_section(ui);
                            ui.add_space(section_gap);
                            ui.separator();
                            self.render_colors_section(ui);
                        });
                });
            })
            .response;
        draw_panel_divider(ui, resp.rect.right_top(), resp.rect.right_bottom());
    }

    /// Renders the scrollable horizontal top context strip for `SlimRailTopStrip`.
    pub(super) fn render_top_options_strip(&mut self, ui: &mut egui::Ui) {
        let palette = theme::active_palette(ui.ctx());
        let modal_open = self.state.modal != ActiveModal::None;
        let resp = egui::Panel::top("tool_options_strip")
            .show_separator_line(false)
            .frame(palette.side_panel_frame())
            .show(ui, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("tool_options_strip_scroll")
                        .auto_shrink([false, true])
                        .content_margin(focus_scroll_margin(ui.ctx()))
                        .animated(false)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                self.render_tool_options_strip_contents(ui);
                            });
                        });
                });
            })
            .response;
        draw_panel_divider(ui, resp.rect.left_bottom(), resp.rect.right_bottom());
    }

    /// Renders the slim 52 pt left tool rail for `SlimRailTopStrip`.
    pub(super) fn render_slim_tool_rail(&mut self, ui: &mut egui::Ui) {
        let palette = theme::active_palette(ui.ctx());
        let show_hints = self.state.preferences.show_shortcut_hints;
        let modal_open = self.state.modal != ActiveModal::None;
        let resp = egui::Panel::left("slim_tool_rail")
            .show_separator_line(false)
            .resizable(false)
            .exact_size(SLIM_RAIL_WIDTH)
            .frame(palette.side_panel_frame())
            .show(ui, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("slim_tool_rail_scroll")
                        .auto_shrink([false, false])
                        .content_margin(focus_scroll_margin(ui.ctx()))
                        .animated(false)
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                for tool in tool_order() {
                                    let selected = self.state.tool == tool;
                                    if paint_slim_tool_tile(ui, tool, selected, show_hints)
                                        .clicked()
                                    {
                                        self.state.set_tool(tool);
                                    }
                                }
                            });
                        });
                });
            })
            .response;
        draw_panel_divider(ui, resp.rect.right_top(), resp.rect.right_bottom());
    }

    fn render_tools_grid(&mut self, ui: &mut egui::Ui) {
        let compact = self.state.preferences.chrome_density == ChromeDensity::Compact;
        let show_hints = self.state.preferences.show_shortcut_hints;
        let badge = if show_hints {
            format!("[{}]", tool_hotkey(self.state.tool))
        } else {
            String::new()
        };
        section_header_row(ui, "01 // TOOLS", &badge);
        ui.add_space(if compact { 2.0 } else { 4.0 });
        egui::Grid::new("pixel_tools_grid")
            .spacing([4.0, if compact { 2.0 } else { 4.0 }])
            .show(ui, |ui| {
                for (idx, tool) in tool_order().enumerate() {
                    let selected = self.state.tool == tool;
                    if paint_tool_tile(ui, tool, selected, compact, show_hints).clicked() {
                        self.state.set_tool(tool);
                    }
                    if idx % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
    }

    /// Renders the bottom monospace status bar preserving exact middle-dot status segments
    /// and bottom-right Undo/Redo quick controls.
    pub(super) fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let palette = theme::active_palette(ui.ctx());
        let can_undo = self.state.history.can_undo();
        let can_redo = self.state.history.can_redo();
        let modal_open = self.state.modal != ActiveModal::None;
        let show_timeline = self.state.show_history_timeline;
        let mut history_cmd = None;
        let mut toggle_timeline = false;
        let resp = egui::Panel::bottom("status_bar")
            .show_separator_line(false)
            .frame(palette.ground_panel_frame())
            .show(ui, |ui| {
                // Lay out fixed right-side controls first so flexible status text truncates
                // strictly within the remaining left space without overlapping them.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (chevron, timeline_tooltip) = if show_timeline {
                        (ActionGlyph::ChevronDown, "Hide history timeline")
                    } else {
                        (ActionGlyph::ChevronUp, "Show history timeline")
                    };
                    let chevron_bitmap = action_bitmap(chevron);
                    let icon_size = bitmap_logical_size(ui.painter(), &chevron_bitmap, 1.0);
                    let gap = 4.0;
                    let mode = if modal_open {
                        TileMode::Disabled
                    } else {
                        tile_mode_from_selected(show_timeline)
                    };
                    let fg_probe = match mode {
                        TileMode::Selected => palette.text_inverse,
                        TileMode::Disabled => palette.text_secondary.gamma_multiply(0.45),
                        TileMode::Normal => palette.text,
                    };
                    let timeline_font = theme::chrome_font_id(ui.ctx(), 11.0);
                    let probe_galley = ui.painter().layout_no_wrap(
                        "Timeline".to_owned(),
                        timeline_font.clone(),
                        fg_probe,
                    );
                    let total_w = probe_galley.size().x + gap + icon_size.x;
                    let min_chip_h = if theme::active_a11y(ui.ctx()).large_targets {
                        theme::LARGE_TARGET_MIN
                    } else {
                        22.0
                    };
                    let chip_size = egui::vec2(
                        (total_w + 14.0).max(82.0),
                        (icon_size.y + 6.0).max(min_chip_h),
                    );
                    let (chip_rect, timeline_resp, chip_fg) =
                        allocate_styled_tile(ui, chip_size, mode);
                    let galley =
                        ui.painter()
                            .layout_no_wrap("Timeline".to_owned(), timeline_font, chip_fg);
                    let start_x = chip_rect.center().x - total_w * 0.5;
                    ui.painter().galley(
                        egui::pos2(start_x, galley.size().y.mul_add(-0.5, chip_rect.center().y)),
                        galley.clone(),
                        chip_fg,
                    );
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(
                            icon_size.x.mul_add(0.5, start_x + galley.size().x + gap),
                            chip_rect.center().y,
                        ),
                        icon_size,
                    );
                    paint_bitmap_with(ui.painter(), icon_rect, &chevron_bitmap, 1.0, chip_fg, None);
                    timeline_resp.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            !modal_open,
                            show_timeline,
                            "Toggle History Timeline",
                        )
                    });
                    let timeline_resp = timeline_resp.on_hover_text(timeline_tooltip);
                    if timeline_resp.clicked() {
                        timeline_resp.surrender_focus();
                        toggle_timeline = true;
                    }
                    history_cmd = render_history_actions_ui(ui, can_undo, can_redo, !modal_open);
                    let left_rect = ui.available_rect_before_wrap();
                    ui.allocate_ui_with_layout(
                        left_rect.size(),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_clip_rect(ui.clip_rect().intersect(left_rect));
                            self.render_status_bar_text(ui, left_rect.width());
                        },
                    );
                });
            })
            .response;
        if toggle_timeline {
            self.state.toggle_history_timeline();
        }
        if let Some(cmd) = history_cmd {
            self.state.handle_shortcut(cmd);
        }
        draw_panel_divider(ui, resp.rect.left_top(), resp.rect.right_top());
    }

    fn status_message_for_width(&self, ui: &egui::Ui, palette: theme::ThemePalette) -> String {
        if !self.state.is_pixel_grid_zoom_notice() {
            return self.state.status_message.clone();
        }
        let full_w = ui
            .painter()
            .layout_no_wrap(
                self.state.status_message.clone(),
                theme::chrome_font_id(ui.ctx(), 11.5),
                palette.text_secondary,
            )
            .size()
            .x;
        if full_w > ui.available_width() {
            self.state.compact_pixel_grid_notice()
        } else {
            self.state.status_message.clone()
        }
    }

    fn render_status_bar_text(&self, ui: &mut egui::Ui, max_width: f32) {
        let palette = theme::active_palette(ui.ctx());
        let summary = self.state.status_bar_summary();
        if let Some((facts, _)) = summary.rsplit_once(" · ") {
            let dirty = self.state.canvas.is_dirty();
            let state_word = crate::state::dirty_status_word(dirty);
            let (state_glyph, state_color) = if dirty {
                (ActionGlyph::Modified, palette.status_waiting)
            } else {
                (ActionGlyph::Clean, palette.status_live)
            };
            let font_id = theme::chrome_font_id(ui.ctx(), 11.5);
            let word_galley =
                ui.painter()
                    .layout_no_wrap(state_word.to_owned(), font_id.clone(), state_color);
            let bitmap = action_bitmap(state_glyph);
            let icon_size = bitmap_logical_size(ui.painter(), &bitmap, 1.0);
            let icon_gap = 4.0;
            let state_w = icon_size.x + icon_gap + word_galley.size().x;
            let msg_reserve = if self.state.status_message.is_empty() {
                0.0
            } else {
                let raw_msg_w = ui
                    .painter()
                    .layout_no_wrap(
                        self.state.status_message.clone(),
                        font_id,
                        palette.text_secondary,
                    )
                    .size()
                    .x
                    + 18.0;
                if self.state.is_pixel_grid_zoom_notice() {
                    raw_msg_w.min((max_width - state_w - 46.0).max(64.0))
                } else {
                    raw_msg_w.min(64.0)
                }
            };
            let facts_budget = (max_width - state_w - msg_reserve - 6.0).max(40.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.scope(|ui| {
                    ui.set_max_width(facts_budget);
                    ui.add(
                        egui::Label::new(mono(ui.ctx(), format!("{facts} · "), 11.5, palette.text))
                            .truncate(),
                    );
                });
                let (badge_rect, badge_resp) = ui.allocate_exact_size(
                    egui::vec2(state_w, word_galley.size().y.max(icon_size.y).max(12.0)),
                    egui::Sense::hover(),
                );
                let icon_rect = egui::Rect::from_center_size(
                    egui::pos2(
                        icon_size.x.mul_add(0.5, badge_rect.min.x),
                        badge_rect.center().y,
                    ),
                    icon_size,
                );
                paint_bitmap_with(
                    ui.painter(),
                    icon_rect,
                    &bitmap,
                    1.0,
                    state_color,
                    Some(state_color),
                );
                ui.painter().galley(
                    egui::pos2(
                        badge_rect.min.x + icon_size.x + icon_gap,
                        word_galley.size().y.mul_add(-0.5, badge_rect.center().y),
                    ),
                    word_galley,
                    state_color,
                );
                badge_resp
                    .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, state_word));
            });
        } else {
            ui.add(egui::Label::new(mono(ui.ctx(), summary, 11.5, palette.text)).truncate());
        }
        if !self.state.status_message.is_empty() && ui.available_width() > 28.0 {
            ui.separator();
            let display_msg = self.status_message_for_width(ui, palette);
            ui.add(
                egui::Label::new(mono(ui.ctx(), display_msg, 11.5, palette.text_secondary))
                    .truncate(),
            );
        }
    }
}
