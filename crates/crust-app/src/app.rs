//! Thin `eframe::App` declarative view rendering [`PaintAppState`].

use crust_core::{Color, ImageTransform, Tool};
use eframe::egui;

use crate::clipboard::{ArboardClipboard, ImageClipboard};
use crate::state::{ActiveModal, PaintAppState, PendingAction, PointerButton, ShortcutCommand};
use crate::theme;

mod chrome;
mod pixel_icons;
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
        let mut app = Self::with_clipboard(Box::new(ArboardClipboard::default()));
        app.theme_applied = true;
        app
    }

    /// Creates a [`PaintApp`] backed by the provided [`ImageClipboard`] backend (for tests).
    #[must_use]
    pub fn with_clipboard(clipboard: Box<dyn ImageClipboard>) -> Self {
        let mut app = Self::default();
        app.state.set_clipboard_backend(clipboard);
        app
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

    fn forward_text_clipboard_events(&mut self, ctx: &egui::Context) {
        let (want_copy, want_cut, want_paste) = ctx.input(|i| {
            let ctrl = i.modifiers.command;
            let has_copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            let has_cut = i.events.iter().any(|e| matches!(e, egui::Event::Cut));
            let has_paste = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
            (
                ctrl && i.key_pressed(egui::Key::C) && !has_copy,
                ctrl && i.key_pressed(egui::Key::X) && !has_cut,
                ctrl && i.key_pressed(egui::Key::V) && !has_paste,
            )
        });
        if want_copy {
            ctx.input_mut(|i| i.events.push(egui::Event::Copy));
        }
        if want_cut {
            ctx.input_mut(|i| i.events.push(egui::Event::Cut));
        }
        if want_paste
            && let Some(text) = self.state.read_clipboard_text()
            && !text.is_empty()
        {
            let normalized = text.replace("\r\n", "\n");
            ctx.input_mut(|i| i.events.push(egui::Event::Paste(normalized)));
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let modal_open = self.state.modal != ActiveModal::None;
        let text_focus = ctx.egui_wants_keyboard_input();
        let text_entry_open = self.state.text_entry.is_some();

        if text_focus {
            self.forward_text_clipboard_events(ctx);
        }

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
            if let Some(clip_cmd) = i.events.iter().find_map(|event| match event {
                egui::Event::Cut => Some(ShortcutCommand::Cut),
                egui::Event::Copy => Some(ShortcutCommand::Copy),
                egui::Event::Paste(_) | egui::Event::PasteImage(_) => Some(ShortcutCommand::Paste),
                _ => None,
            }) {
                return Some(clip_cmd);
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

            if let Some(tool) = pixel_icons::TOOL_BINDINGS
                .iter()
                .find_map(|&(tool, key, _)| i.key_pressed(key).then_some(tool))
            {
                return Some(ShortcutCommand::SelectTool(tool));
            }
            if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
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

    fn menu_button(ui: &mut egui::Ui, label: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
        let popup_key = ui.scope_id().with(("crust_menu_popup_id", label));
        let is_open = ui
            .data(|d| d.get_temp::<egui::Id>(popup_key))
            .is_some_and(|popup_id| egui::Popup::is_id_open(ui.ctx(), popup_id));
        let mut button = egui::Button::new(label);
        if is_open {
            button = button.fill(theme::SURFACE_HOVER).stroke(egui::Stroke::new(
                theme::HAIRLINE_WIDTH,
                theme::ACCENT_LAVENDER,
            ));
        }
        let (resp, _) = egui::containers::menu::MenuButton::from_button(button)
            .config(egui::containers::menu::MenuConfig::new().style(theme::crust_menu_style))
            .ui(ui, add_contents);
        let popup_id = egui::Popup::default_response_id(&resp);
        ui.data_mut(|d| d.insert_temp(popup_key, popup_id));
    }

    fn ui_file_menu(&mut self, ui: &mut egui::Ui) {
        Self::menu_button(ui, "File", |ui| {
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
        Self::menu_button(ui, "Edit", |ui| {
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
            if ui
                .add_enabled(has_selection, egui::Button::new("Cut (Ctrl+X)"))
                .clicked()
            {
                self.state.cut_selection();
                ui.close();
            }
            if ui.button("Copy (Ctrl+C)").clicked() {
                self.state.copy_selection();
                ui.close();
            }
            if ui.button("Paste (Ctrl+V)").clicked() {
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
        Self::menu_button(ui, "Image", |ui| {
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

    fn ui_view_menu(&mut self, ui: &mut egui::Ui) {
        Self::menu_button(ui, "View", |ui| {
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
    }

    fn ui_menu_bar(&mut self, ui: &mut egui::Ui) {
        self.render_top_bar(ui);
    }

    fn ui_tool_panel(&mut self, ui: &mut egui::Ui) {
        self.render_left_sidebar(ui);
    }

    fn ui_status_bar(&mut self, ui: &mut egui::Ui) {
        self.render_status_bar(ui);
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

        let enter_pressed = !just_opened && ctx.input(|i| i.key_pressed(egui::Key::Enter));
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
        self.state
            .set_max_texture_side(ctx.input(|i| u32::try_from(i.max_texture_side).ok()));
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

    fn run_frame_shapes(
        ctx: &egui::Context,
        app: &mut PaintApp,
        input: egui::RawInput,
    ) -> Vec<egui::epaint::ClippedShape> {
        let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
        output.textures_delta.clear();
        output.shapes
    }

    fn walk_shapes(
        shape: &egui::Shape,
        highlight_rects: &mut Vec<egui::Rect>,
        texts: &mut Vec<(String, egui::Rect)>,
    ) {
        match shape {
            egui::Shape::Vec(items) => {
                for item in items {
                    walk_shapes(item, highlight_rects, texts);
                }
            }
            egui::Shape::Rect(rect) => {
                if rect.fill == crate::theme::SURFACE_HOVER
                    && rect.stroke.color == crate::theme::ACCENT_LAVENDER
                    && rect.stroke.width > 0.0
                {
                    highlight_rects.push(rect.rect);
                }
            }
            egui::Shape::Text(text) => {
                texts.push((
                    text.galley.text().to_owned(),
                    egui::Rect::from_min_size(text.pos, text.galley.size()),
                ));
            }
            _ => {}
        }
    }

    fn extract_highlights_and_texts(
        clipped: &[egui::epaint::ClippedShape],
    ) -> (Vec<egui::Rect>, Vec<(String, egui::Rect)>) {
        let mut highlight_rects = Vec::new();
        let mut texts = Vec::new();
        for entry in clipped {
            walk_shapes(&entry.shape, &mut highlight_rects, &mut texts);
        }
        (highlight_rects, texts)
    }

    #[test]
    fn headless_menu_hover_and_open_header_highlight_painted() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();

        // Initial frame to lay out top menu bar and locate the "File" header.
        let shapes = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
        let (_, texts) = extract_highlights_and_texts(&shapes);
        let file_pos = texts
            .iter()
            .find(|(label, _)| label == "File")
            .expect("missing File menu label")
            .1
            .center();

        // Hovering "File" highlights the header with SURFACE_HOVER + ACCENT_LAVENDER border.
        let hover_shapes = run_frame_shapes(
            &ctx,
            &mut app,
            viewport_input(vec![egui::Event::PointerMoved(file_pos)]),
        );
        let (hover_rects, _) = extract_highlights_and_texts(&hover_shapes);
        assert!(
            hover_rects.iter().any(|r| r.contains(file_pos)),
            "hovered File menu header was not painted with SURFACE_HOVER + ACCENT_LAVENDER"
        );

        // Clicking "File" opens the dropdown popup.
        run_frame_shapes(
            &ctx,
            &mut app,
            viewport_input(vec![egui::Event::PointerButton {
                pos: file_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }]),
        );
        run_frame_shapes(
            &ctx,
            &mut app,
            viewport_input(vec![egui::Event::PointerButton {
                pos: file_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }]),
        );
        // Popup opens cleanly on the following frame after toggle.
        let open_shapes = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
        let (_, open_texts) = extract_highlights_and_texts(&open_shapes);
        let new_item_pos = open_texts
            .iter()
            .find(|(label, _)| label == "New... (Ctrl+N)")
            .expect("missing opened File dropdown item")
            .1
            .center();

        // Moving pointer onto "New... (Ctrl+N)" keeps "File" header highlighted AND highlights the item.
        let item_hover_shapes = run_frame_shapes(
            &ctx,
            &mut app,
            viewport_input(vec![egui::Event::PointerMoved(new_item_pos)]),
        );
        let (item_hover_rects, _) = extract_highlights_and_texts(&item_hover_shapes);
        assert!(
            item_hover_rects.iter().any(|r| r.contains(file_pos)),
            "open File header lost highlight when pointer moved into dropdown"
        );
        assert!(
            item_hover_rects.iter().any(|r| r.contains(new_item_pos)),
            "hovered dropdown item did not render SURFACE_HOVER + ACCENT_LAVENDER border"
        );
    }
}
