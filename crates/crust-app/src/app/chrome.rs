//! Pixel-art / OpenCode-inspired declarative chrome sections for [`PaintApp`].

use crust_core::{Color, PALETTE_16, Tool};
use eframe::egui;

use super::pixel_icons::{
    ActionGlyph, action_bitmap, paint_bitmap, paint_brand_mark, tool_bitmap, tool_hotkey,
};
use super::{PaintApp, TOOLS, from_color32, to_color32};
use crate::state::{BRUSH_PRESETS, MAX_BRUSH_SIZE, MIN_BRUSH_SIZE, tool_label};
use crate::theme;

const TOOL_TILE_SIZE: egui::Vec2 = egui::vec2(49.0, 42.0);
const TOOL_ICON_AREA: egui::Vec2 = egui::vec2(24.0, 22.0);

fn mono(text: impl Into<String>, size: f32, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text)
        .font(egui::FontId::monospace(size))
        .color(color)
}

fn format_hex_rgb(color: Color) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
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

fn compact_icon_action_button(
    ui: &mut egui::Ui,
    glyph: ActionGlyph,
    enabled: bool,
    a11y_label: &str,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 22.0), sense);
    let bg = if enabled && resp.hovered() {
        theme::PANEL
    } else {
        theme::GROUND
    };
    let border = if enabled && resp.hovered() {
        egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_LAVENDER)
    } else {
        theme::subtle_stroke()
    };
    let fg = if enabled {
        theme::TEXT
    } else {
        theme::BORDER_SUBTLE
    };
    ui.painter().rect(
        rect,
        theme::RADIUS_FRAME,
        bg,
        border,
        egui::StrokeKind::Inside,
    );
    paint_bitmap(ui.painter(), rect, &action_bitmap(glyph), 2.0, fg);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, a11y_label));
    resp.on_hover_text(tooltip)
}

fn compact_text_chip_button(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::click());
    let (bg, border) = if resp.hovered() {
        (
            theme::PANEL,
            egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_LAVENDER),
        )
    } else {
        (theme::GROUND, theme::subtle_stroke())
    };
    ui.painter().rect(
        rect,
        theme::RADIUS_FRAME,
        bg,
        border,
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::monospace(11.0),
        theme::TEXT,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    resp.on_hover_text(tooltip)
}

fn compact_preset_pill(ui: &mut egui::Ui, selected: bool, label: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 22.0), egui::Sense::click());
    let (fill, stroke, text_color) = if selected {
        (
            theme::ACCENT_CORAL,
            egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_CORAL),
            theme::VIEWPORT,
        )
    } else if resp.hovered() {
        (
            theme::PANEL,
            egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_LAVENDER),
            theme::TEXT,
        )
    } else {
        (theme::GROUND, theme::subtle_stroke(), theme::TEXT)
    };
    ui.painter().rect(
        rect,
        theme::RADIUS_FRAME,
        fill,
        stroke,
        egui::StrokeKind::Inside,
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

fn paint_tool_tile(ui: &mut egui::Ui, tool: Tool, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(TOOL_TILE_SIZE, egui::Sense::click());
    let (fill, stroke, fg_color, key_color) = if selected {
        (
            theme::ACCENT_CORAL,
            egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_CORAL),
            theme::VIEWPORT,
            theme::VIEWPORT,
        )
    } else if resp.hovered() {
        (
            theme::PANEL,
            egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_LAVENDER),
            theme::TEXT,
            theme::TEXT_SECONDARY,
        )
    } else {
        (
            theme::GROUND,
            theme::subtle_stroke(),
            theme::TEXT,
            theme::TEXT_SECONDARY,
        )
    };
    ui.painter().rect(
        rect,
        theme::RADIUS_FRAME,
        fill,
        stroke,
        egui::StrokeKind::Inside,
    );

    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.center().y - 3.0),
        TOOL_ICON_AREA,
    );
    paint_bitmap(ui.painter(), icon_rect, &tool_bitmap(tool), 2.0, fg_color);

    ui.painter().text(
        egui::pos2(rect.max.x - 4.0, rect.max.y - 3.0),
        egui::Align2::RIGHT_BOTTOM,
        tool_hotkey(tool),
        egui::FontId::monospace(9.5),
        key_color,
    );

    let label = tool_label(tool);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    resp.on_hover_text(format!("{label} ({})", tool_hotkey(tool)))
}

fn draw_panel_divider(painter: &egui::Painter, a: egui::Pos2, b: egui::Pos2) {
    painter.line_segment([a, b], theme::subtle_stroke());
}

enum QuickAction {
    None,
    Undo,
    Redo,
    ZoomIn,
    ZoomOut,
    ResetZoom,
}

fn render_quick_actions_ui(
    ui: &mut egui::Ui,
    zoom: f32,
    can_undo: bool,
    can_redo: bool,
) -> QuickAction {
    let mut action = QuickAction::None;
    let zoom_pct = (zoom * 100.0).round();
    if compact_text_chip_button(ui, 22.0, "+", "Zoom In (Ctrl+=)").clicked() {
        action = QuickAction::ZoomIn;
    }
    if compact_text_chip_button(
        ui,
        46.0,
        &format!("{zoom_pct:.0}%"),
        "Reset Zoom 100% (Ctrl+0)",
    )
    .clicked()
    {
        action = QuickAction::ResetZoom;
    }
    if compact_text_chip_button(ui, 22.0, "-", "Zoom Out (Ctrl+-)").clicked() {
        action = QuickAction::ZoomOut;
    }
    if compact_icon_action_button(
        ui,
        ActionGlyph::Redo,
        can_redo,
        "Quick Redo",
        "Redo (Ctrl+Y)",
    )
    .clicked()
    {
        action = QuickAction::Redo;
    }
    if compact_icon_action_button(
        ui,
        ActionGlyph::Undo,
        can_undo,
        "Quick Undo",
        "Undo (Ctrl+Z)",
    )
    .clicked()
    {
        action = QuickAction::Undo;
    }
    action
}

impl PaintApp {
    /// Renders the top OpenCode-style menu bar, document status chip, and quick controls.
    pub(super) fn render_top_bar(&mut self, ui: &mut egui::Ui) {
        let mut quick = QuickAction::None;
        let zoom = self.state.zoom;
        let can_undo = self.state.history.can_undo();
        let can_redo = self.state.history.can_redo();
        let resp = egui::Panel::top("menu_bar")
            .frame(theme::ground_panel_frame())
            .show(ui, |ui| {
                egui::Sides::new().show(
                    ui,
                    |ui| {
                        let (logo_rect, _) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        paint_brand_mark(
                            ui.painter(),
                            logo_rect,
                            theme::ACCENT_CORAL,
                            theme::SPARK,
                        );
                        ui.label(mono("CRUST", 12.0, theme::SPARK).strong());
                        ui.separator();

                        egui::MenuBar::new().ui(ui, |ui| {
                            self.ui_file_menu(ui);
                            self.ui_edit_menu(ui);
                            self.ui_image_menu(ui);
                            self.ui_view_menu(ui);
                        });

                        ui.separator();
                        self.render_doc_chip(ui);
                    },
                    |ui| {
                        quick = render_quick_actions_ui(ui, zoom, can_undo, can_redo);
                    },
                );
            })
            .response;
        match quick {
            QuickAction::None => {}
            QuickAction::Undo => {
                let _ = self.state.undo();
            }
            QuickAction::Redo => {
                let _ = self.state.redo();
            }
            QuickAction::ZoomIn => self.state.zoom_in(),
            QuickAction::ZoomOut => self.state.zoom_out(),
            QuickAction::ResetZoom => self.state.reset_zoom(),
        }
        draw_panel_divider(
            ui.painter(),
            resp.rect.left_bottom(),
            resp.rect.right_bottom(),
        );
    }

    fn render_doc_chip(&self, ui: &mut egui::Ui) {
        let name = self
            .state
            .active_path
            .as_deref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("Untitled");
        let w = self.state.canvas.width();
        let h = self.state.canvas.height();
        let dirty = self.state.canvas.is_dirty();
        egui::Frame::new()
            .fill(theme::PANEL)
            .stroke(theme::subtle_stroke())
            .corner_radius(egui::CornerRadius::same(theme::RADIUS_FRAME))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    if dirty {
                        ui.label(mono("◆", 10.5, theme::STATUS_WAITING));
                    }
                    ui.label(mono(
                        format!("{name} · {w}×{h}"),
                        11.0,
                        theme::TEXT_SECONDARY,
                    ));
                });
            });
    }

    /// Renders the left pixel-art tool grid, brush size section, and palette sidebar.
    pub(super) fn render_left_sidebar(&mut self, ui: &mut egui::Ui) {
        let resp = egui::Panel::left("tool_panel")
            .resizable(false)
            .exact_size(176.0)
            .frame(theme::side_panel_frame())
            .show(ui, |ui| {
                self.render_tools_grid(ui);
                ui.add_space(6.0);
                ui.separator();
                self.render_brush_section(ui);
                ui.add_space(6.0);
                ui.separator();
                self.render_palette_section(ui);
            })
            .response;
        draw_panel_divider(
            ui.painter(),
            resp.rect.right_top(),
            resp.rect.right_bottom(),
        );
    }

    fn render_tools_grid(&mut self, ui: &mut egui::Ui) {
        let badge = format!("[{}]", tool_hotkey(self.state.tool));
        section_header_row(ui, "TOOLS", &badge);
        ui.add_space(4.0);
        egui::Grid::new("pixel_tools_grid")
            .spacing([4.0, 4.0])
            .show(ui, |ui| {
                for (idx, tool) in TOOLS.iter().copied().enumerate() {
                    let selected = self.state.tool == tool;
                    if paint_tool_tile(ui, tool, selected).clicked() {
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
        let label = section_header_row(ui, "BRUSH", &size_badge);
        ui.add_space(3.0);

        let mut size = self.state.style.size;
        if ui
            .add(egui::Slider::new(&mut size, MIN_BRUSH_SIZE..=MAX_BRUSH_SIZE).show_value(false))
            .labelled_by(label)
            .changed()
        {
            self.state.set_brush_size(size);
        }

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
            .spacing([2.0, 2.0])
            .show(ui, |ui| {
                for (idx, color) in PALETTE_16.iter().copied().enumerate() {
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                    let border = if color == self.state.primary_color {
                        egui::Stroke::new(1.5, theme::ACCENT_CORAL)
                    } else if color == self.state.secondary_color {
                        egui::Stroke::new(1.5, theme::ACCENT_LAVENDER)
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

    /// Renders the bottom monospace status bar preserving exact middle-dot status segments.
    pub(super) fn render_status_bar(&self, ui: &mut egui::Ui) {
        let resp = egui::Panel::bottom("status_bar")
            .frame(theme::ground_panel_frame())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let summary = self.state.status_bar_summary();
                    if let Some((facts, state_label)) = summary.rsplit_once(" · ") {
                        let state_color = if self.state.canvas.is_dirty() {
                            theme::STATUS_WAITING
                        } else {
                            theme::STATUS_LIVE
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.label(mono(format!("{facts} · "), 11.5, theme::TEXT));
                            ui.label(mono(state_label, 11.5, state_color));
                        });
                    } else {
                        ui.label(mono(summary, 11.5, theme::TEXT));
                    }
                    ui.separator();
                    ui.label(mono(
                        &self.state.status_message,
                        11.5,
                        theme::TEXT_SECONDARY,
                    ));
                });
            })
            .response;
        draw_panel_divider(ui.painter(), resp.rect.left_top(), resp.rect.right_top());
    }
}
