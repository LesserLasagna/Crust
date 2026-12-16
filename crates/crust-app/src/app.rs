//! Thin `eframe::App` declarative view rendering [`PaintAppState`].

use crust_core::{Color, ImageTransform, PALETTE_16, Tool};
use eframe::egui;

use crate::state::{
    ActiveModal, BRUSH_PRESETS, MAX_BRUSH_SIZE, MIN_BRUSH_SIZE, PaintAppState, PendingAction,
    PointerButton, ShortcutCommand, tool_label,
};
use crate::theme;

mod text_overlay;

const TOOLS: [Tool; 9] = [
    Tool::Select,
    Tool::Pencil,
    Tool::Eraser,
    Tool::Fill,
    Tool::Line,
    Tool::Rect,
    Tool::Ellipse,
    Tool::Eyedropper,
    Tool::Text,
];

/// Renders an uppercase section header in `theme::SPARK`.
fn section_header(ui: &mut egui::Ui, title: &str) -> egui::Id {
    ui.label(egui::RichText::new(title).color(theme::SPARK).strong())
        .id
}

/// Renders a tool or preset toggle button with high-contrast `VIEWPORT` text on `ACCENT_CORAL`
/// when active, and `TEXT` with `BORDER_VIOLET` hairline framing when inactive.
fn forge_selectable_button(ui: &mut egui::Ui, selected: bool, label: &str) -> egui::Response {
    let text_color = if selected {
        theme::VIEWPORT
    } else {
        theme::TEXT
    };
    let mut button =
        egui::Button::selectable(selected, egui::RichText::new(label).color(text_color))
            .corner_radius(theme::RADIUS_FRAME);
    if selected {
        button = button.fill(theme::ACCENT_CORAL).stroke(egui::Stroke::new(
            theme::HAIRLINE_WIDTH,
            theme::ACCENT_CORAL,
        ));
    } else {
        button = button.stroke(theme::hairline_stroke());
    }
    ui.add(button)
}

/// Converts a [`Color`] to [`egui::Color32`].
fn to_color32(color: Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

/// Converts an [`egui::Color32`] to [`Color`].
fn from_color32(color: egui::Color32) -> Color {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color::rgba(r, g, b, a)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenModalKind {
    None,
    ConfirmUnsaved,
    NewCanvas,
    ResizeCanvas,
    OpenPath,
    SaveAsPath,
}

const fn modal_kind(modal: &ActiveModal) -> OpenModalKind {
    match modal {
        ActiveModal::None => OpenModalKind::None,
        ActiveModal::ConfirmUnsaved { .. } => OpenModalKind::ConfirmUnsaved,
        ActiveModal::NewCanvas { .. } => OpenModalKind::NewCanvas,
        ActiveModal::ResizeCanvas { .. } => OpenModalKind::ResizeCanvas,
        ActiveModal::OpenPath { .. } => OpenModalKind::OpenPath,
        ActiveModal::SaveAsPath { .. } => OpenModalKind::SaveAsPath,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModalOutcome {
    None,
    Confirm,
    Discard,
    Cancel,
}

fn forge_primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(theme::VIEWPORT))
        .fill(theme::ACCENT_CORAL)
        .stroke(egui::Stroke::new(
            theme::HAIRLINE_WIDTH,
            theme::ACCENT_CORAL,
        ))
        .corner_radius(theme::RADIUS_FRAME);
    ui.add(btn)
}

fn forge_secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(theme::TEXT))
        .stroke(theme::hairline_stroke())
        .corner_radius(theme::RADIUS_FRAME);
    ui.add(btn)
}

/// Top-level `eframe` application wrapper holding document state and GPU textures.
pub struct PaintApp {
    state: PaintAppState,
    texture: Option<egui::TextureHandle>,
    checker_texture: Option<egui::TextureHandle>,
    last_title: String,
    theme_applied: bool,
    last_modal_kind: OpenModalKind,
    /// Screen rectangle of the canvas image from the latest frame.
    canvas_rect: Option<egui::Rect>,
    /// Identity of the text entry the `Place Text` overlay showed last frame.
    text_overlay_entry_id: Option<u64>,
    /// Measured screen rectangle of the `Place Text` overlay window from the latest frame.
    text_overlay_rect: Option<egui::Rect>,
}

impl Default for PaintApp {
    fn default() -> Self {
        let state = PaintAppState::default();
        let last_title = state.window_title();
        Self {
            state,
            texture: None,
            checker_texture: None,
            last_title,
            theme_applied: false,
            last_modal_kind: OpenModalKind::None,
            canvas_rect: None,
            text_overlay_entry_id: None,
            text_overlay_rect: None,
        }
    }
}

impl PaintApp {
    /// Creates a new [`PaintApp`] with default state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new [`PaintApp`] and immediately applies the `forge` theme to `ctx`.
    #[must_use]
    pub fn new_with_ctx(ctx: &egui::Context) -> Self {
        theme::apply_forge_theme(ctx);
        Self {
            theme_applied: true,
            ..Self::default()
        }
    }

    fn sync_texture(&mut self, ctx: &egui::Context) {
        if !self.state.texture_dirty && self.texture.is_some() {
            return;
        }
        let w = usize::try_from(self.state.canvas.width()).unwrap_or(1);
        let h = usize::try_from(self.state.canvas.height()).unwrap_or(1);
        let rgba = self.state.display_rgba();
        let image = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba);
        match &mut self.texture {
            Some(handle) => handle.set(image, egui::TextureOptions::NEAREST),
            None => {
                self.texture =
                    Some(ctx.load_texture("crust_canvas", image, egui::TextureOptions::NEAREST));
            }
        }
        self.state.texture_dirty = false;
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let modal_open = self.state.modal != ActiveModal::None;
        let text_focus = ctx.egui_wants_keyboard_input();
        let text_entry_open = self.state.text_entry.is_some();

        let cmd = ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                return Some(ShortcutCommand::CancelOrCloseModal);
            }
            if modal_open {
                return None;
            }
            let ctrl = i.modifiers.command;
            let shift = i.modifiers.shift;
            if text_focus {
                if text_entry_open && ctrl && i.key_pressed(egui::Key::S) {
                    return Some(if shift {
                        ShortcutCommand::SaveAs
                    } else {
                        ShortcutCommand::Save
                    });
                }
                return None;
            }
            if ctrl && shift && i.key_pressed(egui::Key::Z) {
                return Some(ShortcutCommand::Redo);
            }
            if ctrl && shift && i.key_pressed(egui::Key::S) {
                return Some(ShortcutCommand::SaveAs);
            }
            if ctrl {
                if i.key_pressed(egui::Key::Z) {
                    return Some(ShortcutCommand::Undo);
                }
                if i.key_pressed(egui::Key::Y) {
                    return Some(ShortcutCommand::Redo);
                }
                if i.key_pressed(egui::Key::S) {
                    return Some(ShortcutCommand::Save);
                }
                if i.key_pressed(egui::Key::O) {
                    return Some(ShortcutCommand::Open);
                }
                if i.key_pressed(egui::Key::N) {
                    return Some(ShortcutCommand::New);
                }
                if i.key_pressed(egui::Key::X) {
                    return Some(ShortcutCommand::Cut);
                }
                if i.key_pressed(egui::Key::C) {
                    return Some(ShortcutCommand::Copy);
                }
                if i.key_pressed(egui::Key::V) {
                    return Some(ShortcutCommand::Paste);
                }
                if i.key_pressed(egui::Key::Equals) || i.key_pressed(egui::Key::Plus) {
                    return Some(ShortcutCommand::ZoomIn);
                }
                if i.key_pressed(egui::Key::Minus) {
                    return Some(ShortcutCommand::ZoomOut);
                }
                if i.key_pressed(egui::Key::Num0) {
                    return Some(ShortcutCommand::ResetZoom);
                }
                return None;
            }

            if i.key_pressed(egui::Key::B) {
                Some(ShortcutCommand::SelectTool(Tool::Pencil))
            } else if i.key_pressed(egui::Key::E) {
                Some(ShortcutCommand::SelectTool(Tool::Eraser))
            } else if i.key_pressed(egui::Key::G) {
                Some(ShortcutCommand::SelectTool(Tool::Fill))
            } else if i.key_pressed(egui::Key::L) {
                Some(ShortcutCommand::SelectTool(Tool::Line))
            } else if i.key_pressed(egui::Key::R) {
                Some(ShortcutCommand::SelectTool(Tool::Rect))
            } else if i.key_pressed(egui::Key::O) {
                Some(ShortcutCommand::SelectTool(Tool::Ellipse))
            } else if i.key_pressed(egui::Key::I) {
                Some(ShortcutCommand::SelectTool(Tool::Eyedropper))
            } else if i.key_pressed(egui::Key::S) {
                Some(ShortcutCommand::SelectTool(Tool::Select))
            } else if i.key_pressed(egui::Key::T) {
                Some(ShortcutCommand::SelectTool(Tool::Text))
            } else if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
                Some(ShortcutCommand::DeleteSelection)
            } else if i.key_pressed(egui::Key::Enter) {
                Some(ShortcutCommand::ConfirmSelection)
            } else if i.key_pressed(egui::Key::OpenBracket) {
                Some(ShortcutCommand::DecreaseBrushSize)
            } else if i.key_pressed(egui::Key::CloseBracket) {
                Some(ShortcutCommand::IncreaseBrushSize)
            } else {
                None
            }
        });

        if let Some(command) = cmd {
            self.state.handle_shortcut(command);
        }
    }

    fn ui_file_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("File", |ui| {
            if ui.button("New... (Ctrl+N)").clicked() {
                self.state.request_new_canvas();
                ui.close();
            }
            if ui.button("Open... (Ctrl+O)").clicked() {
                self.state.request_open_path();
                ui.close();
            }
            if ui.button("Save (Ctrl+S)").clicked() {
                self.state.save();
                ui.close();
            }
            if ui.button("Save As... (Ctrl+Shift+S)").clicked() {
                self.state.open_save_as_modal();
                ui.close();
            }
            ui.separator();
            if ui.button("Quit").clicked() {
                self.state.request_quit();
                ui.close();
            }
        });
    }

    fn ui_edit_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Edit", |ui| {
            let can_undo = self.state.history.can_undo();
            if ui
                .add_enabled(can_undo, egui::Button::new("Undo (Ctrl+Z)"))
                .clicked()
            {
                let _ = self.state.undo();
                ui.close();
            }
            let can_redo = self.state.history.can_redo();
            if ui
                .add_enabled(can_redo, egui::Button::new("Redo (Ctrl+Y)"))
                .clicked()
            {
                let _ = self.state.redo();
                ui.close();
            }
            ui.separator();
            let has_selection = self.state.selection.is_some();
            let has_clipboard = self.state.clipboard.is_some();
            if ui
                .add_enabled(has_selection, egui::Button::new("Cut (Ctrl+X)"))
                .clicked()
            {
                self.state.cut_selection();
                ui.close();
            }
            if ui
                .add_enabled(has_selection, egui::Button::new("Copy (Ctrl+C)"))
                .clicked()
            {
                self.state.copy_selection();
                ui.close();
            }
            if ui
                .add_enabled(has_clipboard, egui::Button::new("Paste (Ctrl+V)"))
                .clicked()
            {
                self.state.paste_selection();
                ui.close();
            }
            if ui
                .add_enabled(has_selection, egui::Button::new("Delete (Del)"))
                .clicked()
            {
                self.state.delete_selection();
                ui.close();
            }
            if ui
                .add_enabled(has_selection, egui::Button::new("Crop to Selection"))
                .clicked()
            {
                self.state.crop_to_selection();
                ui.close();
            }
            ui.separator();
            if ui.button("Clear Canvas").clicked() {
                self.state.clear_canvas();
                ui.close();
            }
            if ui.button("Resize...").clicked() {
                self.state.open_resize_modal();
                ui.close();
            }
        });
    }

    fn ui_image_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Image", |ui| {
            for (label, transform) in [
                ("Rotate 90° CW", ImageTransform::Rotate90Cw),
                ("Rotate 90° CCW", ImageTransform::Rotate90Ccw),
                ("Rotate 180°", ImageTransform::Rotate180),
            ] {
                if ui.button(label).clicked() {
                    self.state.apply_transform(transform);
                    ui.close();
                }
            }
            ui.separator();
            for (label, transform) in [
                ("Flip Horizontal", ImageTransform::FlipHorizontal),
                ("Flip Vertical", ImageTransform::FlipVertical),
            ] {
                if ui.button(label).clicked() {
                    self.state.apply_transform(transform);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Invert Colors").clicked() {
                self.state.apply_transform(ImageTransform::InvertColors);
                ui.close();
            }
        });
    }

    fn ui_menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("menu_bar")
            .frame(theme::ground_panel_frame())
            .show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    self.ui_file_menu(ui);
                    self.ui_edit_menu(ui);
                    self.ui_image_menu(ui);
                    ui.menu_button("View", |ui| {
                        if ui.button("Zoom In (Ctrl+=)").clicked() {
                            self.state.zoom_in();
                            ui.close();
                        }
                        if ui.button("Zoom Out (Ctrl+-)").clicked() {
                            self.state.zoom_out();
                            ui.close();
                        }
                        if ui.button("Reset Zoom 100% (Ctrl+0)").clicked() {
                            self.state.reset_zoom();
                            ui.close();
                        }
                    });
                });
            });
    }

    fn ui_tools_section(&mut self, ui: &mut egui::Ui) {
        section_header(ui, "TOOLS");
        for tool in TOOLS {
            let selected = self.state.tool == tool;
            if forge_selectable_button(ui, selected, tool_label(tool)).clicked() {
                self.state.set_tool(tool);
            }
        }
    }

    fn ui_brush_size_section(&mut self, ui: &mut egui::Ui) {
        let label = section_header(ui, "SIZE");
        let mut size = self.state.style.size;
        if ui
            .add(egui::Slider::new(&mut size, MIN_BRUSH_SIZE..=MAX_BRUSH_SIZE).suffix(" px"))
            .labelled_by(label)
            .changed()
        {
            self.state.set_brush_size(size);
        }
        ui.horizontal_wrapped(|ui| {
            for preset in BRUSH_PRESETS {
                if forge_selectable_button(
                    ui,
                    self.state.style.size == preset,
                    &format!("{preset}"),
                )
                .clicked()
                {
                    self.state.set_brush_size(preset);
                }
            }
        });

        let mut filled = self.state.style.filled;
        ui.add_enabled_ui(
            matches!(self.state.tool, Tool::Rect | Tool::Ellipse),
            |ui| {
                if ui.checkbox(&mut filled, "Filled shape").changed() {
                    self.state.set_filled(filled);
                }
            },
        );
    }

    fn ui_colors_section(&mut self, ui: &mut egui::Ui) {
        section_header(ui, "COLORS");
        ui.horizontal(|ui| {
            let swatch_radius = egui::CornerRadius::same(theme::RADIUS_FRAME);
            let (fg_rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(fg_rect, swatch_radius, to_color32(self.state.primary_color));
            ui.painter().rect_stroke(
                fg_rect,
                swatch_radius,
                egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_CORAL),
                egui::StrokeKind::Inside,
            );
            let (bg_rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
            ui.painter().rect_filled(
                bg_rect,
                swatch_radius,
                to_color32(self.state.secondary_color),
            );
            ui.painter().rect_stroke(
                bg_rect,
                swatch_radius,
                theme::hairline_stroke(),
                egui::StrokeKind::Inside,
            );
            if ui.button("Swap").clicked() {
                self.state.swap_colors();
            }
        });

        let mut fg = to_color32(self.state.primary_color);
        if ui.color_edit_button_srgba(&mut fg).changed() {
            self.state.set_primary_color(from_color32(fg));
        }

        egui::Grid::new("palette_16")
            .spacing([3.0, 3.0])
            .show(ui, |ui| {
                for (idx, color) in PALETTE_16.iter().copied().enumerate() {
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                    let border = if color == self.state.primary_color {
                        egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_CORAL)
                    } else if color == self.state.secondary_color {
                        egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::ACCENT_LAVENDER)
                    } else {
                        theme::hairline_stroke()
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

    fn ui_tool_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("tool_panel")
            .resizable(false)
            .exact_size(176.0)
            .frame(theme::side_panel_frame())
            .show(ui, |ui| {
                self.ui_tools_section(ui);
                ui.separator();
                self.ui_brush_size_section(ui);
                ui.separator();
                self.ui_colors_section(ui);
            });
    }

    fn ui_status_bar(&self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status_bar")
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
                            ui.label(egui::RichText::new(format!("{facts} · ")).color(theme::TEXT));
                            ui.label(egui::RichText::new(state_label).color(state_color));
                        });
                    } else {
                        ui.label(egui::RichText::new(summary).color(theme::TEXT));
                    }
                    ui.separator();
                    ui.label(
                        egui::RichText::new(&self.state.status_message)
                            .color(theme::TEXT_SECONDARY),
                    );
                });
            });
    }

    fn checker_texture(&mut self, ctx: &egui::Context) -> &egui::TextureHandle {
        self.checker_texture.get_or_insert_with(|| {
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [2, 2],
                &[
                    0x20, 0x25, 0x38, 0xff, 0x29, 0x2f, 0x44, 0xff, 0x29, 0x2f, 0x44, 0xff, 0x20,
                    0x25, 0x38, 0xff,
                ],
            );
            ctx.load_texture("crust_checker", img, egui::TextureOptions::NEAREST_REPEAT)
        })
    }

    /// Paints one axis-aligned outline edge clipped to `visible` before generating dashes.
    fn paint_outline_edge(
        painter: &egui::Painter,
        start: egui::Pos2,
        end: egui::Pos2,
        visible: egui::Rect,
        bg_stroke: egui::Stroke,
        fg_stroke: egui::Stroke,
    ) {
        let horizontal = (start.y - end.y).abs() <= f32::EPSILON;
        let (coord, perp_min, perp_max, clip_min, clip_max, span_min, span_max) = if horizontal {
            (
                start.y,
                visible.min.y,
                visible.max.y,
                visible.min.x,
                visible.max.x,
                start.x,
                end.x,
            )
        } else {
            (
                start.x,
                visible.min.x,
                visible.max.x,
                visible.min.y,
                visible.max.y,
                start.y,
                end.y,
            )
        };
        if coord < perp_min || coord > perp_max {
            return;
        }
        let a = span_min.max(clip_min);
        let b = span_max.min(clip_max);
        if a >= b {
            return;
        }
        let dash_start = if a > span_min {
            a - (a - span_min).rem_euclid(8.0)
        } else {
            a
        };
        let make = |t| {
            if horizontal {
                egui::pos2(t, coord)
            } else {
                egui::pos2(coord, t)
            }
        };
        painter.line_segment([make(a), make(b)], bg_stroke);
        painter.add(egui::Shape::dashed_line(
            &[make(dash_start), make(b)],
            fg_stroke,
            4.0,
            4.0,
        ));
    }

    /// Paints a dashed outline around the selection or the text placement box.
    fn paint_selection_outline(&self, painter: &egui::Painter, rect: egui::Rect) {
        let Some((sx, sy, sw, sh)) = self
            .state
            .text_entry_outline_rect()
            .or_else(|| self.state.selection_outline_rect())
        else {
            return;
        };
        let clip = painter.clip_rect().intersect(rect);
        if clip.width() <= 0.0 || clip.height() <= 0.0 {
            return;
        }
        let visible = clip.expand(theme::HAIRLINE_WIDTH);
        #[expect(
            clippy::cast_precision_loss,
            reason = "canvas coordinates and selection sizes fit within f32 precision"
        )]
        let (min_x, min_y, max_x, max_y) = (
            (sx as f32).mul_add(self.state.zoom, rect.min.x),
            (sy as f32).mul_add(self.state.zoom, rect.min.y),
            ((sx + i64::from(sw)) as f32).mul_add(self.state.zoom, rect.min.x),
            ((sy + i64::from(sh)) as f32).mul_add(self.state.zoom, rect.min.y),
        );
        let bg = egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::TEXT);
        let fg = egui::Stroke::new(theme::HAIRLINE_WIDTH, theme::VIEWPORT);
        let tl = egui::pos2(min_x, min_y);
        let tr = egui::pos2(max_x, min_y);
        let br = egui::pos2(max_x, max_y);
        let bl = egui::pos2(min_x, max_y);
        for (start, end) in [(tl, tr), (tr, br), (bl, br), (tl, bl)] {
            Self::paint_outline_edge(painter, start, end, visible, bg, fg);
        }
    }

    /// Returns whether `Shift` was held on the pointer-release event that stopped the drag.
    fn drag_stop_shift(response: &egui::Response, fallback: bool) -> bool {
        let stopped_button = [egui::PointerButton::Primary, egui::PointerButton::Secondary]
            .into_iter()
            .find(|&button| response.drag_stopped_by(button));
        let Some(button) = stopped_button else {
            return fallback;
        };
        response.ctx.input(|i| {
            i.events
                .iter()
                .rev()
                .find_map(|event| match event {
                    egui::Event::PointerButton {
                        button: event_button,
                        pressed: false,
                        modifiers,
                        ..
                    } if *event_button == button => Some(modifiers.shift),
                    _ => None,
                })
                .unwrap_or(fallback)
        })
    }

    fn handle_viewport_pointer(&mut self, response: &egui::Response, rect: egui::Rect) {
        if self.state.modal != ActiveModal::None {
            return;
        }
        let shift = response.ctx.input(|i| i.modifiers.shift);
        let drag_stopped = response.drag_stopped();
        let active_shift = if drag_stopped {
            Self::drag_stop_shift(response, shift)
        } else {
            shift
        };
        if self.state.set_shape_constraint(active_shift) {
            response.ctx.request_repaint();
        }
        let point = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
            .and_then(|pos| {
                let rel = pos - rect.min;
                self.state.canvas_point_from_offset(rel.x, rel.y)
            });
        self.state.set_cursor_pos(point);

        if let Some(p) = point {
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.state.begin_stroke(p, PointerButton::Primary);
            } else if response.clicked_by(egui::PointerButton::Primary) {
                if self.state.tool == Tool::Select {
                    if !self.state.selection_contains(p) {
                        self.state.commit_floating_selection();
                    }
                } else {
                    self.state.begin_stroke(p, PointerButton::Primary);
                    self.state.end_stroke();
                }
            } else if response.drag_started_by(egui::PointerButton::Secondary) {
                self.state.begin_stroke(p, PointerButton::Secondary);
            } else if response.clicked_by(egui::PointerButton::Secondary) {
                self.state.begin_stroke(p, PointerButton::Secondary);
                self.state.end_stroke();
            } else if response.dragged() {
                self.state.continue_stroke(p);
            }
        }
        if drag_stopped {
            self.state.end_stroke();
            let _ = self.state.set_shape_constraint(shift);
        }
    }

    fn ui_viewport(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(theme::viewport_panel_frame())
            .show(ui, |ui| {
                egui::ScrollArea::both().show(ui, |ui| {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "canvas dimensions are <= 16_384 and fit exactly in f32"
                    )]
                    let canvas_size = egui::vec2(
                        self.state.canvas.width() as f32 * self.state.zoom,
                        self.state.canvas.height() as f32 * self.state.zoom,
                    );
                    let (rect, response) =
                        ui.allocate_exact_size(canvas_size, egui::Sense::click_and_drag());
                    self.canvas_rect = Some(rect);

                    let painter = ui.painter_at(rect);
                    let ctx = ui.ctx().clone();
                    let checker_id = self.checker_texture(&ctx).id();
                    let uv = egui::Rect::from_min_max(
                        egui::pos2(0.0, 0.0),
                        (rect.size() / 16.0).to_pos2(),
                    );
                    painter.image(checker_id, rect, uv, egui::Color32::WHITE);

                    if let Some(tex) = &self.texture {
                        painter.image(
                            tex.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                    ui.painter().rect_stroke(
                        rect,
                        0.0,
                        theme::hairline_stroke(),
                        egui::StrokeKind::Outside,
                    );

                    self.paint_selection_outline(&painter, rect);
                    self.handle_viewport_pointer(&response, rect);
                });
            });
    }

    fn ui_modal_body(&mut self, ui: &mut egui::Ui, just_opened: bool) {
        match &mut self.state.modal {
            ActiveModal::ConfirmUnsaved { action } => {
                let prompt = match action {
                    PendingAction::NewCanvas => {
                        "You have unsaved changes. Save before creating a new canvas?"
                    }
                    PendingAction::OpenPath => {
                        "You have unsaved changes. Save before opening another file?"
                    }
                    PendingAction::Quit => "You have unsaved changes. Save before quitting?",
                };
                ui.label(prompt);
            }
            ActiveModal::NewCanvas {
                width_text,
                height_text,
                error,
            }
            | ActiveModal::ResizeCanvas {
                width_text,
                height_text,
                error,
            } => {
                ui.horizontal(|ui| {
                    let label = ui.label("Width:");
                    let field = ui.text_edit_singleline(width_text).labelled_by(label.id);
                    if just_opened {
                        field.request_focus();
                    }
                });
                ui.horizontal(|ui| {
                    let label = ui.label("Height:");
                    ui.text_edit_singleline(height_text).labelled_by(label.id);
                });
                if let Some(msg) = error {
                    ui.colored_label(theme::STATUS_ERROR, msg.as_str());
                }
            }
            ActiveModal::OpenPath { path_text, error }
            | ActiveModal::SaveAsPath { path_text, error } => {
                let label = ui.label("PNG file path:");
                let field = ui.text_edit_singleline(path_text).labelled_by(label.id);
                if just_opened {
                    field.request_focus();
                }
                if let Some(msg) = error {
                    ui.colored_label(theme::STATUS_ERROR, msg.as_str());
                }
            }
            ActiveModal::None => {}
        }
    }

    fn ui_modal_buttons(&self, ui: &mut egui::Ui, enter_pressed: bool) -> ModalOutcome {
        let is_confirm_unsaved = matches!(self.state.modal, ActiveModal::ConfirmUnsaved { .. });
        ui.horizontal(|ui| {
            if is_confirm_unsaved {
                let save_clicked = forge_primary_button(ui, "Save").clicked();
                let discard_clicked = forge_secondary_button(ui, "Discard").clicked();
                let cancel_clicked = forge_secondary_button(ui, "Cancel").clicked();
                if cancel_clicked {
                    ModalOutcome::Cancel
                } else if discard_clicked {
                    ModalOutcome::Discard
                } else if save_clicked || enter_pressed {
                    ModalOutcome::Confirm
                } else {
                    ModalOutcome::None
                }
            } else {
                let ok_clicked = forge_primary_button(ui, "OK").clicked();
                let cancel_clicked = forge_secondary_button(ui, "Cancel").clicked();
                if cancel_clicked {
                    ModalOutcome::Cancel
                } else if ok_clicked || enter_pressed {
                    ModalOutcome::Confirm
                } else {
                    ModalOutcome::None
                }
            }
        })
        .inner
    }

    fn apply_modal_outcome(&mut self, outcome: ModalOutcome) {
        match outcome {
            ModalOutcome::None => {}
            ModalOutcome::Cancel => match self.state.modal {
                ActiveModal::ConfirmUnsaved { .. } => self.state.confirm_unsaved_cancel(),
                _ => self.state.close_modal(),
            },
            ModalOutcome::Discard => self.state.confirm_unsaved_discard(),
            ModalOutcome::Confirm => match self.state.modal {
                ActiveModal::ConfirmUnsaved { .. } => self.state.confirm_unsaved_save(),
                ActiveModal::NewCanvas { .. } => self.state.confirm_new_canvas(),
                ActiveModal::ResizeCanvas { .. } => self.state.confirm_resize_canvas(),
                ActiveModal::OpenPath { .. } => self.state.confirm_open_path(),
                ActiveModal::SaveAsPath { .. } => self.state.confirm_save_as_path(),
                ActiveModal::None => {}
            },
        }
    }

    fn ui_modals(&mut self, ctx: &egui::Context) {
        let kind = modal_kind(&self.state.modal);
        if kind == OpenModalKind::None {
            self.last_modal_kind = OpenModalKind::None;
            return;
        }
        let just_opened = self.last_modal_kind != kind;
        self.last_modal_kind = kind;

        let enter_pressed = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let mut outcome = ModalOutcome::None;

        let title = match &self.state.modal {
            ActiveModal::None => return,
            ActiveModal::ConfirmUnsaved { .. } => "Unsaved Changes",
            ActiveModal::NewCanvas { .. } => "New Canvas",
            ActiveModal::ResizeCanvas { .. } => "Resize Canvas",
            ActiveModal::OpenPath { .. } => "Open PNG",
            ActiveModal::SaveAsPath { .. } => "Save PNG As",
        };

        egui::Window::new(title)
            .frame(theme::modal_frame())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                self.ui_modal_body(ui, just_opened);
                outcome = self.ui_modal_buttons(ui, enter_pressed);
            });

        self.apply_modal_outcome(outcome);
    }

    /// Renders the full UI tree for one frame (called by `eframe::App::ui` and headless tests).
    pub fn render_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.theme_applied {
            theme::apply_forge_theme(&ctx);
            self.theme_applied = true;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.state.should_quit {
            if self.state.canvas.is_dirty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.state.request_quit();
            } else {
                self.state.should_quit = true;
            }
        }
        self.handle_shortcuts(&ctx);
        self.ui_menu_bar(ui);
        self.ui_tool_panel(ui);
        self.ui_status_bar(ui);
        self.sync_texture(&ctx);
        self.ui_viewport(ui);
        self.ui_text_overlay(&ctx);
        self.ui_modals(&ctx);

        let title = self.state.window_title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        if self.state.should_quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for PaintApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render_ui(ui);
    }
}

#[cfg(test)]
mod tests {
    use crust_core::{Color, Point, Tool};
    use eframe::egui;

    use super::{OpenModalKind, PaintApp, from_color32, to_color32};
    use crate::state::{ActiveModal, PendingAction, PointerButton};

    fn key_press(key: egui::Key, ctrl: bool, shift: bool) -> egui::RawInput {
        let modifiers = egui::Modifiers {
            ctrl,
            command: ctrl,
            shift,
            ..Default::default()
        };
        egui::RawInput {
            events: vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                },
            ],
            ..Default::default()
        }
    }

    fn run_frame(ctx: &egui::Context, app: &mut PaintApp, input: egui::RawInput) {
        let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
        output.textures_delta.clear();
    }

    #[test]
    fn color32_conversions_round_trip() {
        let opaque = Color::rgb(12, 34, 56);
        assert_eq!(from_color32(to_color32(opaque)), opaque);
        let semi = Color::rgba(200, 100, 50, 200);
        let round = from_color32(to_color32(semi));
        assert_eq!(round.a, 200);
    }

    #[test]
    fn headless_render_frames_modals_and_shortcuts() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();

        // Frame 1: builds textures and renders all panels
        run_frame(&ctx, &mut app, egui::RawInput::default());
        assert!(!app.state.texture_dirty);
        assert!(app.texture.is_some());
        assert!(app.checker_texture.is_some());

        // Frame 2: dirty texture re-upload + title update + quit command
        app.state
            .begin_stroke(Point::new(2, 2), PointerButton::Primary);
        app.state.end_stroke();
        app.state.should_quit = true;
        run_frame(&ctx, &mut app, egui::RawInput::default());
        assert!(!app.state.texture_dirty);

        // Single-key tool & brush shortcuts
        for (key, expected) in [
            (egui::Key::E, Tool::Eraser),
            (egui::Key::G, Tool::Fill),
            (egui::Key::L, Tool::Line),
            (egui::Key::R, Tool::Rect),
            (egui::Key::O, Tool::Ellipse),
            (egui::Key::I, Tool::Eyedropper),
            (egui::Key::S, Tool::Select),
            (egui::Key::T, Tool::Text),
            (egui::Key::B, Tool::Pencil),
        ] {
            run_frame(&ctx, &mut app, key_press(key, false, false));
            assert_eq!(app.state.tool, expected);
        }
        run_frame(
            &ctx,
            &mut app,
            key_press(egui::Key::CloseBracket, false, false),
        );
        assert_eq!(app.state.style.size, 2);
        run_frame(
            &ctx,
            &mut app,
            key_press(egui::Key::OpenBracket, false, false),
        );
        assert_eq!(app.state.style.size, 1);

        // Ctrl shortcuts (zoom, undo/redo, modals)
        run_frame(&ctx, &mut app, key_press(egui::Key::Equals, true, false));
        assert!((app.state.zoom - 2.0).abs() < f32::EPSILON);
        run_frame(&ctx, &mut app, key_press(egui::Key::Minus, true, false));
        run_frame(&ctx, &mut app, key_press(egui::Key::Num0, true, false));
        run_frame(&ctx, &mut app, key_press(egui::Key::Z, true, false));
        run_frame(&ctx, &mut app, key_press(egui::Key::Y, true, false));
        run_frame(&ctx, &mut app, key_press(egui::Key::Z, true, true));
        run_frame(&ctx, &mut app, key_press(egui::Key::S, true, false));
        assert!(matches!(app.state.modal, ActiveModal::SaveAsPath { .. }));
        run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
        assert_eq!(app.state.modal, ActiveModal::None);

        for (key, shift) in [
            (egui::Key::S, true),
            (egui::Key::O, false),
            (egui::Key::N, false),
        ] {
            run_frame(&ctx, &mut app, key_press(key, true, shift));
            assert_ne!(app.state.modal, ActiveModal::None);
            run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
        }
    }

    #[test]
    fn headless_viewport_pointer_drag() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        let screen = Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1024.0, 768.0),
        ));
        let p1 = egui::pos2(260.0, 120.0);
        let p2 = egui::pos2(275.0, 135.0);
        run_frame(
            &ctx,
            &mut app,
            egui::RawInput {
                screen_rect: screen,
                events: vec![
                    egui::Event::PointerMoved(p1),
                    egui::Event::PointerButton {
                        pos: p1,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
        );
        run_frame(
            &ctx,
            &mut app,
            egui::RawInput {
                screen_rect: screen,
                events: vec![
                    egui::Event::PointerMoved(p2),
                    egui::Event::PointerButton {
                        pos: p2,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
        );
    }

    fn viewport_input(events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1024.0, 768.0),
            )),
            events,
            ..Default::default()
        }
    }

    fn begin_non_square_shift_rect_drag() -> (egui::Context, PaintApp, egui::Pos2) {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        app.state.set_tool(Tool::Rect);
        let shift = egui::Modifiers::SHIFT;
        let p1 = egui::pos2(260.0, 120.0);
        let p2 = egui::pos2(270.0, 124.0);
        let p3 = egui::pos2(300.0, 134.0);
        run_frame(
            &ctx,
            &mut app,
            viewport_input(vec![
                egui::Event::ModifiersChanged(shift),
                egui::Event::PointerMoved(p1),
            ]),
        );
        run_frame(
            &ctx,
            &mut app,
            viewport_input(vec![egui::Event::PointerButton {
                pos: p1,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: shift,
            }]),
        );
        run_frame(
            &ctx,
            &mut app,
            viewport_input(vec![egui::Event::PointerMoved(p2)]),
        );
        run_frame(
            &ctx,
            &mut app,
            viewport_input(vec![egui::Event::PointerMoved(p3)]),
        );
        assert!(app.state.constrain_shapes);
        assert!(!app.state.canvas.is_dirty());
        (ctx, app, p3)
    }

    fn black_pixel_bounds(canvas: &crust_core::Canvas) -> (i32, i32, i32, i32) {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for y in 0..i32::try_from(canvas.height()).unwrap() {
            for x in 0..i32::try_from(canvas.width()).unwrap() {
                if canvas.get_pixel(x, y) == Some(Color::BLACK) {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        (min_x, min_y, max_x, max_y)
    }

    #[test]
    fn headless_viewport_shift_drag_commits_a_square() {
        let (ctx, mut app, p3) = begin_non_square_shift_rect_drag();
        run_frame(
            &ctx,
            &mut app,
            viewport_input(vec![egui::Event::PointerButton {
                pos: p3,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::SHIFT,
            }]),
        );

        let (min_x, min_y, max_x, max_y) = black_pixel_bounds(&app.state.canvas);
        assert!(app.state.canvas.is_dirty());
        assert!(max_x - min_x >= 10, "rect too small: {min_x}..{max_x}");
        assert_eq!(max_x - min_x, max_y - min_y);

        run_frame(
            &ctx,
            &mut app,
            viewport_input(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]),
        );
        assert!(!app.state.constrain_shapes);
    }

    #[test]
    fn headless_shift_released_after_mouseup_commits_square() {
        let (ctx, mut app, p3) = begin_non_square_shift_rect_drag();
        run_frame(
            &ctx,
            &mut app,
            viewport_input(vec![
                egui::Event::PointerButton {
                    pos: p3,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::SHIFT,
                },
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            ]),
        );

        let (min_x, min_y, max_x, max_y) = black_pixel_bounds(&app.state.canvas);
        assert!(app.state.canvas.is_dirty());
        assert!(max_x - min_x >= 10, "rect too small: {min_x}..{max_x}");
        assert_eq!(max_x - min_x, max_y - min_y);
        assert!(!app.state.constrain_shapes);
    }

    #[test]
    fn headless_shift_released_before_mouseup_commits_unconstrained() {
        let (ctx, mut app, p3) = begin_non_square_shift_rect_drag();
        run_frame(
            &ctx,
            &mut app,
            viewport_input(vec![
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                egui::Event::PointerButton {
                    pos: p3,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]),
        );

        let (min_x, min_y, max_x, max_y) = black_pixel_bounds(&app.state.canvas);
        assert!(app.state.canvas.is_dirty());
        assert!(max_x - min_x > max_y - min_y);
        assert!(!app.state.constrain_shapes);
    }

    #[test]
    fn headless_render_modals_confirm_and_cancel() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();

        app.state.modal = ActiveModal::NewCanvas {
            width_text: "16".to_owned(),
            height_text: "16".to_owned(),
            error: Some("test err".to_owned()),
        };
        run_frame(&ctx, &mut app, egui::RawInput::default());
        run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
        assert_eq!(app.state.modal, ActiveModal::None);
        assert_eq!(app.state.canvas.width(), 16);

        app.state.modal = ActiveModal::ResizeCanvas {
            width_text: "20".to_owned(),
            height_text: "20".to_owned(),
            error: Some("resize err".to_owned()),
        };
        run_frame(&ctx, &mut app, egui::RawInput::default());
        run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
        assert_eq!(app.state.canvas.width(), 20);

        app.state.modal = ActiveModal::OpenPath {
            path_text: "/nonexistent_crust_test.png".to_owned(),
            error: Some("err".to_owned()),
        };
        run_frame(&ctx, &mut app, egui::RawInput::default());
        run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
        assert!(matches!(
            app.state.modal,
            ActiveModal::OpenPath { error: Some(_), .. }
        ));
        run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
        assert_eq!(app.state.modal, ActiveModal::None);

        app.state.modal = ActiveModal::SaveAsPath {
            path_text: String::new(),
            error: Some("err".to_owned()),
        };
        run_frame(&ctx, &mut app, egui::RawInput::default());
        run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
        assert!(matches!(
            app.state.modal,
            ActiveModal::SaveAsPath { error: Some(_), .. }
        ));
        run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
        assert_eq!(app.state.modal, ActiveModal::None);
    }

    #[test]
    fn headless_render_active_selection_and_shortcuts() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        assert!(app.state.canvas.set_pixel(2, 2, Color::RED));
        assert!(app.state.canvas.set_pixel(3, 3, Color::BLUE));

        // Select via S shortcut and create selection
        run_frame(&ctx, &mut app, key_press(egui::Key::S, false, false));
        assert_eq!(app.state.tool, Tool::Select);
        app.state
            .begin_stroke(Point::new(2, 2), PointerButton::Primary);
        app.state.continue_stroke(Point::new(3, 3));
        // Frame while marquee drag is active renders dashed outline
        run_frame(&ctx, &mut app, egui::RawInput::default());
        app.state.end_stroke();
        assert!(app.state.selection.is_some());

        // Copy (Ctrl+C), Paste (Ctrl+V), Enter commit, Cut (Ctrl+X), Delete
        run_frame(&ctx, &mut app, key_press(egui::Key::C, true, false));
        assert!(app.state.clipboard.is_some());
        run_frame(&ctx, &mut app, key_press(egui::Key::V, true, false));
        assert!(app.state.selection.as_ref().unwrap().floating.is_some());
        // Render frame with floating selection preview and dashed overlay
        run_frame(&ctx, &mut app, egui::RawInput::default());
        run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
        assert!(app.state.selection.is_none());
        assert_eq!(app.state.canvas.get_pixel(0, 0), Some(Color::RED));

        app.state
            .begin_stroke(Point::new(0, 0), PointerButton::Primary);
        app.state.continue_stroke(Point::new(1, 1));
        app.state.end_stroke();
        run_frame(&ctx, &mut app, key_press(egui::Key::X, true, false));
        assert!(app.state.selection.is_none());

        app.state
            .begin_stroke(Point::new(2, 2), PointerButton::Primary);
        app.state.continue_stroke(Point::new(3, 3));
        app.state.end_stroke();
        run_frame(&ctx, &mut app, key_press(egui::Key::Delete, false, false));
        assert!(app.state.selection.is_none());
    }

    #[test]
    fn headless_forge_theme_is_applied() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new_with_ctx(&ctx);
        assert!(app.theme_applied);
        run_frame(&ctx, &mut app, egui::RawInput::default());

        let style = ctx.global_style();
        assert!(style.visuals.dark_mode);
        assert_eq!(style.visuals.panel_fill, crate::theme::GROUND);
        assert_eq!(style.visuals.window_fill, crate::theme::PANEL);
        assert_eq!(style.visuals.extreme_bg_color, crate::theme::VIEWPORT);
        assert_eq!(style.visuals.selection.bg_fill, crate::theme::ACCENT_CORAL);
        assert_eq!(style.visuals.window_shadow, egui::Shadow::NONE);
        assert_eq!(style.visuals.popup_shadow, egui::Shadow::NONE);
        assert!(style.animation_time.abs() < f32::EPSILON);

        let ctx_lazy = egui::Context::default();
        let mut lazy_app = PaintApp::new();
        assert!(!lazy_app.theme_applied);
        run_frame(&ctx_lazy, &mut lazy_app, egui::RawInput::default());
        assert!(lazy_app.theme_applied);
        assert_eq!(
            ctx_lazy.global_style().visuals.panel_fill,
            crate::theme::GROUND
        );
    }

    fn close_request_input() -> egui::RawInput {
        let mut input = egui::RawInput::default();
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        input
    }

    fn run_frame_commands(
        ctx: &egui::Context,
        app: &mut PaintApp,
        input: egui::RawInput,
    ) -> Vec<egui::ViewportCommand> {
        let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
        output.textures_delta.clear();
        output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.commands.clone())
            .unwrap_or_default()
    }

    #[test]
    fn headless_viewport_close_interception_and_confirm_unsaved() {
        // Clean canvas allows close immediately without opening ConfirmUnsaved
        let clean_ctx = egui::Context::default();
        let mut clean_app = PaintApp::new();
        let clean_cmds = run_frame_commands(&clean_ctx, &mut clean_app, close_request_input());
        assert!(clean_app.state.should_quit);
        assert_eq!(clean_app.state.modal, ActiveModal::None);
        assert!(clean_cmds.contains(&egui::ViewportCommand::Close));
        assert!(!clean_cmds.contains(&egui::ViewportCommand::CancelClose));

        // Dirty canvas cancels OS close and prompts ConfirmUnsaved { Quit }
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        app.state
            .begin_stroke(Point::new(1, 1), PointerButton::Primary);
        app.state.end_stroke();
        assert!(app.state.canvas.is_dirty());

        let dirty_cmds = run_frame_commands(&ctx, &mut app, close_request_input());
        assert!(dirty_cmds.contains(&egui::ViewportCommand::CancelClose));
        assert!(!dirty_cmds.contains(&egui::ViewportCommand::Close));
        assert!(!app.state.should_quit);
        assert_eq!(
            app.state.modal,
            ActiveModal::ConfirmUnsaved {
                action: PendingAction::Quit
            }
        );
        assert_eq!(app.last_modal_kind, OpenModalKind::ConfirmUnsaved);

        // Escape cancels ConfirmUnsaved
        run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
        assert_eq!(app.state.modal, ActiveModal::None);
        assert_eq!(app.last_modal_kind, OpenModalKind::None);
        assert!(!app.state.should_quit);

        // Ctrl+N on dirty untitled canvas -> ConfirmUnsaved -> Enter -> SaveAsPath tracks variant
        run_frame(&ctx, &mut app, key_press(egui::Key::N, true, false));
        assert_eq!(
            app.state.modal,
            ActiveModal::ConfirmUnsaved {
                action: PendingAction::NewCanvas
            }
        );
        run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
        assert!(matches!(app.state.modal, ActiveModal::SaveAsPath { .. }));
        assert_eq!(app.state.pending_after_save, Some(PendingAction::NewCanvas));
        run_frame(&ctx, &mut app, egui::RawInput::default());
        assert_eq!(app.last_modal_kind, OpenModalKind::SaveAsPath);
    }
}
