//! Pixel-art / OpenCode-inspired declarative chrome sections for [`PaintApp`].

use crust_core::{PALETTE_16, Tool};
use eframe::egui;

use super::pixel_icons::{ActionGlyph, action_bitmap, paint_bitmap, paint_brand_mark, tool_bitmap};
use super::{PaintApp, from_color32, to_color32};
use crate::preferences::{ChromeDensity, format_hex_rgb};
use crate::state::{
    ActiveModal, BRUSH_PRESETS, MAX_BRUSH_SIZE, MIN_BRUSH_SIZE, ShortcutCommand, tool_hotkey,
    tool_label, tool_order,
};
use crate::theme;

const TOOL_TILE_SIZE: egui::Vec2 = egui::vec2(49.0, 42.0);
const COMPACT_TOOL_TILE_SIZE: egui::Vec2 = egui::vec2(49.0, 34.0);
const TOOL_ICON_AREA: egui::Vec2 = egui::vec2(24.0, 22.0);

pub(super) fn mono(text: impl Into<String>, size: f32, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text)
        .font(egui::FontId::monospace(size))
        .color(color)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TileMode {
    Disabled,
    Normal,
    Selected,
}

fn tile_colors(
    mode: TileMode,
    resp: &egui::Response,
    rest_border: Option<egui::Color32>,
    active_fg: Option<egui::Color32>,
) -> (egui::Color32, egui::Stroke, egui::Color32) {
    let enabled = mode != TileMode::Disabled;
    let selected = mode == TileMode::Selected;
    let fill = if selected {
        theme::ACCENT_CORAL
    } else if enabled && resp.hovered() {
        theme::PANEL
    } else {
        theme::GROUND
    };
    let stroke = if resp.has_focus() {
        egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::SPARK)
    } else if selected {
        egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_CORAL)
    } else if enabled && resp.hovered() {
        egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_LAVENDER)
    } else {
        rest_border.map_or_else(theme::subtle_stroke, |color| {
            egui::Stroke::new(theme::HAIRLINE_WIDTH, color)
        })
    };
    let fg = if !enabled {
        theme::BORDER_SUBTLE
    } else if selected {
        theme::VIEWPORT
    } else {
        active_fg.unwrap_or(theme::TEXT)
    };
    (fill, stroke, fg)
}

fn section_header_row(ui: &mut egui::Ui, title: &str, right_badge: &str) -> egui::Id {
    ui.horizontal(|ui| {
        let id = ui.label(mono(title, 11.0, theme::SPARK).strong()).id;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(mono(right_badge, 10.5, theme::TEXT_SECONDARY));
        });
        id
    })
    .inner
}

fn allocate_styled_tile_with(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    mode: TileMode,
    rest_border: Option<egui::Color32>,
    active_fg: Option<egui::Color32>,
) -> (egui::Rect, egui::Response, egui::Color32) {
    let sense = if mode == TileMode::Disabled {
        egui::Sense::hover()
    } else {
        egui::Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let (fill, stroke, fg) = tile_colors(mode, &resp, rest_border, active_fg);
    ui.painter().rect(
        rect,
        theme::RADIUS_FRAME,
        fill,
        stroke,
        egui::StrokeKind::Inside,
    );
    (rect, resp, fg)
}

fn allocate_styled_tile(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    mode: TileMode,
) -> (egui::Rect, egui::Response, egui::Color32) {
    allocate_styled_tile_with(ui, size, mode, None, None)
}

const fn tile_mode_from_enabled(enabled: bool) -> TileMode {
    if enabled {
        TileMode::Normal
    } else {
        TileMode::Disabled
    }
}

const fn tile_mode_from_selected(selected: bool) -> TileMode {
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

fn compact_icon_button(ui: &mut egui::Ui, spec: CompactIconSpec<'_>) -> egui::Response {
    let (rect, resp, fg) = allocate_styled_tile_with(
        ui,
        spec.size,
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

fn compact_icon_action_button(
    ui: &mut egui::Ui,
    glyph: ActionGlyph,
    enabled: bool,
    a11y_label: &str,
    tooltip: &str,
) -> egui::Response {
    compact_icon_button(
        ui,
        CompactIconSpec {
            size: egui::vec2(24.0, 22.0),
            glyph,
            enabled,
            a11y_label,
            tooltip,
            rest_border: None,
            active_fg: None,
        },
    )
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
    let mode = if !enabled {
        TileMode::Disabled
    } else if selected == Some(true) {
        TileMode::Selected
    } else {
        TileMode::Normal
    };
    let (rect, resp, fg) = allocate_styled_tile(ui, size, mode);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::monospace(11.0),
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
    compact_labeled_chip_button(
        ui,
        egui::vec2(width, 22.0),
        enabled,
        None,
        label,
        label,
        tooltip,
    )
}

fn compact_preset_pill(ui: &mut egui::Ui, selected: bool, label: &str) -> egui::Response {
    let (rect, resp, text_color) = allocate_styled_tile(
        ui,
        egui::vec2(24.0, 22.0),
        tile_mode_from_selected(selected),
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::monospace(11.0),
        text_color,
    );
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    resp
}

fn paint_tool_tile(
    ui: &mut egui::Ui,
    tool: Tool,
    selected: bool,
    compact: bool,
    show_shortcut_hints: bool,
) -> egui::Response {
    let tile_size = if compact {
        COMPACT_TOOL_TILE_SIZE
    } else {
        TOOL_TILE_SIZE
    };
    let (rect, resp, fg_color) =
        allocate_styled_tile(ui, tile_size, tile_mode_from_selected(selected));
    let key_color = if selected {
        theme::VIEWPORT
    } else {
        theme::TEXT_SECONDARY
    };

    let y_offset = if show_shortcut_hints { -3.0 } else { 0.0 };
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.center().y + y_offset),
        TOOL_ICON_AREA,
    );
    paint_bitmap(ui.painter(), icon_rect, &tool_bitmap(tool), fg_color);

    if show_shortcut_hints {
        ui.painter().text(
            egui::pos2(rect.max.x - 4.0, rect.max.y - 3.0),
            egui::Align2::RIGHT_BOTTOM,
            tool_hotkey(tool),
            egui::FontId::monospace(9.5),
            key_color,
        );
    }

    let label = tool_label(tool);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    if show_shortcut_hints {
        resp.on_hover_text(format!("{label} ({})", tool_hotkey(tool)))
    } else {
        resp.on_hover_text(label)
    }
}

fn draw_panel_divider(painter: &egui::Painter, a: egui::Pos2, b: egui::Pos2) {
    painter.line_segment([a, b], theme::subtle_stroke());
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
    let plus =
        compact_text_chip_button(ui, 22.0, controls_enabled, "+", "Zoom In (Ctrl+=)").clicked();
    let reset = compact_text_chip_button(
        ui,
        46.0,
        controls_enabled,
        zoom_label,
        "Reset Zoom 100% (Ctrl+0)",
    )
    .clicked();
    let minus =
        compact_text_chip_button(ui, 22.0, controls_enabled, "-", "Zoom Out (Ctrl+-)").clicked();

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

fn compact_save_status_button(
    ui: &mut egui::Ui,
    dirty: bool,
    has_active_path: bool,
    controls_enabled: bool,
) -> bool {
    let (glyph, a11y_label, tooltip, rest_border, active_fg) = if dirty {
        (
            ActionGlyph::Save,
            "Save (unsaved)",
            "Unsaved changes — click to save (Ctrl+S)",
            Some(theme::STATUS_WAITING),
            theme::STATUS_WAITING,
        )
    } else if has_active_path {
        (
            ActionGlyph::Saved,
            "Saved",
            "Saved — click to save (Ctrl+S)",
            None,
            theme::STATUS_LIVE,
        )
    } else {
        (
            ActionGlyph::Saved,
            "Saved",
            "No changes yet — click to save (Ctrl+S)",
            None,
            theme::STATUS_LIVE,
        )
    };
    let resp = compact_icon_button(
        ui,
        CompactIconSpec {
            size: egui::vec2(22.0, 20.0),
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
        let mut quick = QuickAction::None;
        let mut save_clicked = false;
        let zoom_label = self.state.zoom_percent_label();
        let modal_open = self.state.modal != ActiveModal::None;
        let resp = egui::Panel::top("menu_bar")
            .show_separator_line(false)
            .frame(theme::ground_panel_frame())
            .show(ui, |ui| {
                egui::Sides::new().show(
                    ui,
                    |ui| {
                        let (logo_rect, _) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        paint_brand_mark(ui.painter(), logo_rect);
                        ui.label(mono("CRUST", 12.0, theme::SPARK).strong());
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
        draw_panel_divider(
            ui.painter(),
            resp.rect.left_bottom(),
            resp.rect.right_bottom(),
        );
    }

    fn render_doc_chip(&self, ui: &mut egui::Ui, controls_enabled: bool) -> bool {
        let name = self.state.document_name();
        let w = self.state.canvas.width();
        let h = self.state.canvas.height();
        let max_title_w = (ui.available_width() - 155.0).max(72.0);
        egui::Frame::new()
            .fill(theme::PANEL)
            .stroke(theme::subtle_stroke())
            .corner_radius(egui::CornerRadius::same(theme::RADIUS_FRAME))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.scope(|ui| {
                        ui.set_max_width(max_title_w);
                        ui.add(
                            egui::Label::new(mono(
                                format!("{name} · {w}×{h}"),
                                11.0,
                                theme::TEXT_SECONDARY,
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

    /// Renders the left pixel-art tool grid, brush size section, and palette sidebar.
    pub(super) fn render_left_sidebar(&mut self, ui: &mut egui::Ui) {
        let compact = self.state.preferences.chrome_density == ChromeDensity::Compact;
        let section_gap = if compact { 3.0 } else { 6.0 };
        let modal_open = self.state.modal != ActiveModal::None;
        let resp = egui::Panel::left("tool_panel")
            .show_separator_line(false)
            .resizable(false)
            .exact_size(176.0)
            .frame(theme::side_panel_frame())
            .show(ui, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                    self.render_tools_grid(ui);
                    ui.add_space(section_gap);
                    ui.separator();
                    self.render_brush_section(ui);
                    ui.add_space(section_gap);
                    ui.separator();
                    self.render_palette_section(ui);
                });
            })
            .response;
        draw_panel_divider(
            ui.painter(),
            resp.rect.right_top(),
            resp.rect.right_bottom(),
        );
    }

    fn render_tools_grid(&mut self, ui: &mut egui::Ui) {
        let compact = self.state.preferences.chrome_density == ChromeDensity::Compact;
        let show_hints = self.state.preferences.show_shortcut_hints;
        let badge = if show_hints {
            format!("[{}]", tool_hotkey(self.state.tool))
        } else {
            String::new()
        };
        section_header_row(ui, "TOOLS", &badge);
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

    fn render_brush_section(&mut self, ui: &mut egui::Ui) {
        let size_badge = format!("{} px", self.state.style.size);
        let label = section_header_row(ui, "STROKE", &size_badge);
        ui.add_space(3.0);

        let mut size = self.state.style.size;
        ui.scope(|ui| {
            let visuals = &mut ui.style_mut().visuals;
            visuals.widgets.inactive.bg_fill = theme::VIEWPORT;
            visuals.widgets.inactive.weak_bg_fill = theme::VIEWPORT;
            visuals.slider_trailing_fill = true;
            if ui
                .add(
                    egui::Slider::new(&mut size, MIN_BRUSH_SIZE..=MAX_BRUSH_SIZE)
                        .suffix(" px")
                        .trailing_fill(true),
                )
                .labelled_by(label)
                .changed()
            {
                self.state.set_brush_size(size);
            }
        });

        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for preset in BRUSH_PRESETS {
                if compact_preset_pill(ui, self.state.style.size == preset, &format!("{preset}"))
                    .clicked()
                {
                    self.state.set_brush_size(preset);
                }
            }
        });

        ui.add_space(3.0);
        let mut filled = self.state.style.filled;
        ui.add_enabled_ui(
            matches!(self.state.tool, Tool::Rect | Tool::Ellipse),
            |ui| {
                if ui
                    .checkbox(&mut filled, mono("Filled shape", 11.5, theme::TEXT))
                    .changed()
                {
                    self.state.set_filled(filled);
                }
            },
        );
    }

    fn render_palette_section(&mut self, ui: &mut egui::Ui) {
        let hex = format_hex_rgb(self.state.primary_color);
        section_header_row(ui, "COLORS", &hex);
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            let (stack_rect, stack_resp) =
                ui.allocate_exact_size(egui::vec2(34.0, 32.0), egui::Sense::click());
            let bg_rect = egui::Rect::from_min_size(
                egui::pos2(stack_rect.max.x - 20.0, stack_rect.max.y - 20.0),
                egui::vec2(20.0, 20.0),
            );
            let fg_rect = egui::Rect::from_min_size(stack_rect.min, egui::vec2(20.0, 20.0));
            let radius = egui::CornerRadius::same(2);

            ui.painter()
                .rect_filled(bg_rect, radius, to_color32(self.state.secondary_color));
            ui.painter().rect_stroke(
                bg_rect,
                radius,
                theme::hairline_stroke(),
                egui::StrokeKind::Inside,
            );
            ui.painter()
                .rect_filled(fg_rect, radius, to_color32(self.state.primary_color));
            ui.painter().rect_stroke(
                fg_rect,
                radius,
                egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_CORAL),
                egui::StrokeKind::Inside,
            );
            if stack_resp
                .on_hover_text("Click to swap FG / BG colors")
                .clicked()
            {
                self.state.swap_colors();
            }

            let mut fg = to_color32(self.state.primary_color);
            if ui.color_edit_button_srgba(&mut fg).changed() {
                self.state.set_primary_color(from_color32(fg));
            }

            if compact_icon_action_button(
                ui,
                ActionGlyph::Swap,
                true,
                "Swap",
                "Swap primary & secondary colors",
            )
            .clicked()
            {
                self.state.swap_colors();
            }
        });

        ui.add_space(4.0);
        egui::Grid::new("palette_16")
            .min_col_width(0.0)
            .min_row_height(0.0)
            .spacing([2.0, 2.0])
            .show(ui, |ui| {
                for (idx, color) in PALETTE_16.iter().copied().enumerate() {
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                    let border = if color == self.state.primary_color {
                        egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_CORAL)
                    } else if color == self.state.secondary_color {
                        egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_LAVENDER)
                    } else if resp.hovered() {
                        egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::TEXT)
                    } else {
                        theme::subtle_stroke()
                    };
                    ui.painter().rect_filled(rect, 2.0, to_color32(color));
                    ui.painter()
                        .rect_stroke(rect, 2.0, border, egui::StrokeKind::Inside);
                    if resp.clicked_by(egui::PointerButton::Primary) {
                        self.state.set_primary_color(color);
                    } else if resp.clicked_by(egui::PointerButton::Secondary) {
                        self.state.set_secondary_color(color);
                    }
                    if idx % 8 == 7 {
                        ui.end_row();
                    }
                }
            });
    }

    /// Renders the bottom monospace status bar preserving exact middle-dot status segments
    /// and bottom-right Undo/Redo quick controls.
    pub(super) fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let can_undo = self.state.history.can_undo();
        let can_redo = self.state.history.can_redo();
        let modal_open = self.state.modal != ActiveModal::None;
        let show_timeline = self.state.show_history_timeline;
        let mut history_cmd = None;
        let mut toggle_timeline = false;
        let resp = egui::Panel::bottom("status_bar")
            .show_separator_line(false)
            .frame(theme::ground_panel_frame())
            .show(ui, |ui| {
                // Lay out fixed right-side controls first so flexible status text truncates
                // strictly within the remaining left space without overlapping them.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (timeline_text, timeline_tooltip) = if show_timeline {
                        ("Timeline ▾", "Hide history timeline")
                    } else {
                        ("Timeline ▴", "Show history timeline")
                    };
                    let timeline_resp = compact_labeled_chip_button(
                        ui,
                        egui::vec2(82.0, 22.0),
                        !modal_open,
                        Some(show_timeline),
                        timeline_text,
                        "Toggle History Timeline",
                        timeline_tooltip,
                    );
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
        draw_panel_divider(ui.painter(), resp.rect.left_top(), resp.rect.right_top());
    }

    fn render_status_bar_text(&self, ui: &mut egui::Ui, max_width: f32) {
        let summary = self.state.status_bar_summary();
        if let Some((facts, state_label)) = summary.rsplit_once(" · ") {
            let state_color = if self.state.canvas.is_dirty() {
                theme::STATUS_WAITING
            } else {
                theme::STATUS_LIVE
            };
            let font_id = egui::FontId::monospace(11.5);
            let state_w = ui
                .painter()
                .layout_no_wrap(state_label.to_owned(), font_id.clone(), state_color)
                .size()
                .x;
            let msg_reserve = if self.state.status_message.is_empty() {
                0.0
            } else {
                let raw_msg_w = ui
                    .painter()
                    .layout_no_wrap(
                        self.state.status_message.clone(),
                        font_id,
                        theme::TEXT_SECONDARY,
                    )
                    .size()
                    .x
                    + 18.0;
                raw_msg_w.min(64.0)
            };
            let facts_budget = (max_width - state_w - msg_reserve - 6.0).max(40.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.scope(|ui| {
                    ui.set_max_width(facts_budget);
                    ui.add(
                        egui::Label::new(mono(format!("{facts} · "), 11.5, theme::TEXT)).truncate(),
                    );
                });
                ui.label(mono(state_label, 11.5, state_color));
            });
        } else {
            ui.add(egui::Label::new(mono(summary, 11.5, theme::TEXT)).truncate());
        }
        if !self.state.status_message.is_empty() && ui.available_width() > 28.0 {
            ui.separator();
            ui.add(
                egui::Label::new(mono(
                    &self.state.status_message,
                    11.5,
                    theme::TEXT_SECONDARY,
                ))
                .truncate(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crust_core::{PALETTE_16, Tool};
    use eframe::egui;

    use crate::app::{PaintApp, to_color32};
    use crate::state::{ActiveModal, tool_label};
    use crate::theme;

    fn render(ctx: &egui::Context, app: &mut PaintApp) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1024.0, 768.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.render_ui(ui));
        out.textures_delta.clear();
        out
    }

    fn find_text(
        shapes: &[egui::epaint::ClippedShape],
        label: &str,
    ) -> (egui::Pos2, egui::Color32) {
        shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == label => Some((
                    egui::Rect::from_min_size(text.pos, text.galley.size()).center(),
                    text.fallback_color,
                )),
                _ => None,
            })
            .unwrap_or_else(|| panic!("expected text '{label}'"))
    }

    #[test]
    fn palette_16_renders_all_swatches_in_8x2_grid_inside_sidebar() {
        let ctx = egui::Context::default();
        theme::apply_forge_theme(&ctx);
        let mut app = PaintApp::new();
        let out = render(&ctx, &mut app);

        let swatches: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect)
                    if (rect.rect.width() - 18.0).abs() < 0.01
                        && (rect.rect.height() - 18.0).abs() < 0.01
                        && rect.fill != egui::Color32::TRANSPARENT =>
                {
                    Some((rect.rect, rect.fill, clipped.clip_rect))
                }
                _ => None,
            })
            .collect();

        assert_eq!(swatches.len(), PALETTE_16.len());
        for (rect, _, clip) in &swatches {
            assert!(
                rect.left() >= 0.0 && rect.right() <= 176.0,
                "swatch {rect:?} escaped 176pt sidebar"
            );
            assert!(
                clip.contains_rect(*rect),
                "swatch {rect:?} clipped by {clip:?}"
            );
        }

        let unique_coords = |get: fn(&egui::Rect) -> f32| {
            let mut vals: Vec<f32> = swatches.iter().map(|(r, _, _)| get(r)).collect();
            vals.sort_by(f32::total_cmp);
            vals.dedup_by(|a, b| (*a - *b).abs() < 0.5);
            vals
        };
        assert_eq!(unique_coords(egui::Rect::left).len(), 8);
        assert_eq!(unique_coords(egui::Rect::top).len(), 2);

        for color in PALETTE_16 {
            let expected = to_color32(color);
            assert!(
                swatches.iter().any(|(_, fill, _)| *fill == expected),
                "missing palette color {expected:?}"
            );
        }
    }

    #[test]
    fn stroke_slider_rail_contrasts_with_panel_and_header_uses_stroke() {
        let ctx = egui::Context::default();
        theme::apply_forge_theme(&ctx);
        let mut app = PaintApp::new();
        app.state.set_brush_size(32);
        let out = render(&ctx, &mut app);

        let has_stroke_header = out
            .shapes
            .iter()
            .any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "STROKE"));
        let has_brush_header = out
            .shapes
            .iter()
            .any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "BRUSH"));
        assert!(has_stroke_header);
        assert!(!has_brush_header);
        assert_eq!(tool_label(Tool::Pencil), "Pencil");
        assert!(app.state.status_bar_summary().contains("Pencil"));

        let sidebar_bars: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect)
                    if rect.rect.right() <= 176.0
                        && rect.rect.height() > 2.0
                        && rect.rect.height() < 12.0
                        && rect.fill != egui::Color32::TRANSPARENT =>
                {
                    Some((rect.rect, rect.fill))
                }
                _ => None,
            })
            .collect();
        assert!(
            sidebar_bars.iter().any(|(r, fill)| r.width() > 40.0
                && *fill == theme::VIEWPORT
                && *fill != theme::PANEL),
            "expected recessed VIEWPORT slider rail in sidebar bars: {sidebar_bars:?}"
        );
        assert!(
            sidebar_bars
                .iter()
                .any(|(r, fill)| r.width() > 10.0 && *fill == theme::ACCENT_CORAL),
            "expected ACCENT_CORAL trailing fill in sidebar bars: {sidebar_bars:?}"
        );
    }

    #[test]
    fn timeline_toggle_chip_shows_selected_state_when_open_and_normal_when_closed() {
        let ctx = egui::Context::default();
        theme::apply_forge_theme(&ctx);
        let mut app = PaintApp::new();
        assert!(app.state.show_history_timeline);

        let chip_fill = |shapes: &[egui::epaint::ClippedShape], center: egui::Pos2| {
            shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(rect)
                        if (rect.rect.width() - 82.0).abs() < 0.01
                            && (rect.rect.height() - 22.0).abs() < 0.01
                            && rect.rect.contains(center) =>
                    {
                        Some(rect.fill)
                    }
                    _ => None,
                })
                .expect("timeline toggle chip rect")
        };

        let open_out = render(&ctx, &mut app);
        let (open_center, open_fg) = find_text(&open_out.shapes, "Timeline ▾");
        assert_eq!(
            chip_fill(&open_out.shapes, open_center),
            theme::ACCENT_CORAL
        );
        assert_eq!(open_fg, theme::VIEWPORT);

        app.state.toggle_history_timeline();
        let closed_out = render(&ctx, &mut app);
        let (closed_center, closed_fg) = find_text(&closed_out.shapes, "Timeline ▴");
        assert_eq!(chip_fill(&closed_out.shapes, closed_center), theme::GROUND);
        assert_eq!(closed_fg, theme::TEXT);

        app.state.toggle_history_timeline();
        app.state.modal = ActiveModal::About;
        let disabled_out = render(&ctx, &mut app);
        let (disabled_center, disabled_fg) = find_text(&disabled_out.shapes, "Timeline ▾");
        assert_eq!(
            chip_fill(&disabled_out.shapes, disabled_center),
            theme::GROUND
        );
        assert_eq!(disabled_fg, theme::BORDER_SUBTLE);
    }
}
