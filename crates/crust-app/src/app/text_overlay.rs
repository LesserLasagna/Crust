//! Positioned `Place Text` overlay for the Text tool: text field, font size, and actions.

use crust_core::{GLYPH_HEIGHT, MAX_FONT_SIZE, MAX_OUTLINE_WIDTH, MIN_FONT_SIZE, TextAlign};
use eframe::egui;

use super::{
    OpenModalKind, PaintApp, forge_primary_button, forge_secondary_button, from_color32, to_color32,
};
use crate::state::ActiveModal;
use crate::theme;

/// Gap in screen points between the placement box and the overlay window.
const OVERLAY_GAP: f32 = 8.0;

impl PaintApp {
    /// Returns the screen rectangle of the open text placement box, if available.
    fn text_placement_screen_rect(&self) -> Option<egui::Rect> {
        let (rect, (x, y, width, height)) =
            (self.canvas_rect?, self.state.text_entry_outline_rect()?);
        #[expect(
            clippy::cast_precision_loss,
            reason = "canvas coordinates are mapped from f32 pointer positions within ±1e8"
        )]
        let (min_x, min_y, max_x, max_y) = (
            (x as f32).mul_add(self.state.zoom, rect.min.x),
            (y as f32).mul_add(self.state.zoom, rect.min.y),
            ((x + i64::from(width)) as f32).mul_add(self.state.zoom, rect.min.x),
            ((y + i64::from(height)) as f32).mul_add(self.state.zoom, rect.min.y),
        );
        Some(egui::Rect::from_min_max(
            egui::pos2(min_x, min_y),
            egui::pos2(max_x, max_y),
        ))
    }

    /// Returns a screen position for the `Place Text` overlay inside `available` that prefers
    /// below the placement box and falls back above or beside it when near an edge.
    fn text_overlay_pos(&self, available: egui::Rect) -> egui::Pos2 {
        let Some(place) = self.text_placement_screen_rect() else {
            return egui::Pos2::ZERO;
        };
        let size = self
            .text_overlay_rect
            .map_or(egui::vec2(280.0, 180.0), |r| r.size());
        let clamp_x = |px: f32| {
            let max_left = (available.max.x - size.x).max(available.min.x);
            px.clamp(available.min.x, max_left)
        };
        let clamp_y = |py: f32| {
            let max_top = (available.max.y - size.y).max(available.min.y);
            py.clamp(available.min.y, max_top)
        };
        if place.max.y + OVERLAY_GAP + size.y <= available.max.y {
            egui::pos2(clamp_x(place.min.x), place.max.y + OVERLAY_GAP)
        } else if place.min.y - OVERLAY_GAP - size.y >= available.min.y {
            egui::pos2(clamp_x(place.min.x), place.min.y - OVERLAY_GAP - size.y)
        } else if place.max.x + OVERLAY_GAP + size.x <= available.max.x {
            egui::pos2(place.max.x + OVERLAY_GAP, clamp_y(place.min.y))
        } else if place.min.x - OVERLAY_GAP - size.x >= available.min.x {
            egui::pos2(place.min.x - OVERLAY_GAP - size.x, clamp_y(place.min.y))
        } else {
            egui::pos2(clamp_x(place.min.x), clamp_y(available.min.y))
        }
    }

    /// Shows the `Place Text` overlay while a text entry is open and applies its edits.
    pub(super) fn ui_text_overlay(&mut self, ctx: &egui::Context) {
        let Some(entry) = &self.state.text_entry else {
            self.text_overlay_entry_id = None;
            self.text_overlay_rect = None;
            return;
        };
        let entry_id = entry.id;
        let just_opened = self.text_overlay_entry_id != Some(entry_id);
        self.text_overlay_entry_id = Some(entry_id);
        let mut text = entry.text.clone();
        let mut style = TextDraftControls {
            font_size: self.state.font_size,
            align: entry.align,
            fg_color: to_color32(entry.color),
            fg_changed: false,
            outline_width: entry.outline_width,
            outline_color: to_color32(entry.outline_color),
            outline_changed: false,
        };
        let mut place = false;
        let mut cancel = false;
        let pos = self.text_overlay_pos(ctx.content_rect());
        let inert = self.state.modal != ActiveModal::None;
        let uncovered = self.last_modal_kind != OpenModalKind::None && !inert;
        let field_id = egui::Id::unique(("place_text_field", entry_id));
        if just_opened || uncovered {
            ctx.memory_mut(|memory| memory.request_focus(field_id));
        }
        let commit_enter = if inert {
            false
        } else {
            Self::consume_text_enter(ctx, field_id)
        };

        let palette = theme::active_palette(ctx);
        let mut brackets_visible = false;
        let window = egui::Window::new("Place Text")
            .frame(palette.modal_frame())
            .collapsible(false)
            .resizable(false)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                brackets_visible = !ui.is_sizing_pass() && ui.is_visible();
                if inert {
                    ui.disable();
                }
                ui.push_id(entry_id, |ui| {
                    ui.horizontal(|ui| {
                        let label = ui.label("Text:");
                        let field = egui::ScrollArea::vertical()
                            .max_height(120.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut text)
                                        .desired_rows(2)
                                        .desired_width(220.0)
                                        .id(field_id),
                                )
                                .labelled_by(label.id)
                            })
                            .inner;
                        let uncovered_plain_enter = uncovered
                            && !field.has_focus()
                            && ui.input(|i| {
                                Self::key_down_event(i, crate::state::CONFIRM_CHORD.key, |m| {
                                    !m.shift
                                })
                            });
                        if commit_enter || uncovered_plain_enter {
                            place = true;
                        }
                        if (just_opened || uncovered) && !field.has_focus() && !place {
                            field.request_focus();
                        }
                    });
                });
                ui_text_style_controls(ui, &mut style);
                ui.horizontal(|ui| {
                    place |= forge_primary_button(ui, "Place").clicked();
                    cancel = forge_secondary_button(ui, "Cancel").clicked();
                });
            });

        if let Some(inner) = window {
            theme::paint_window_brackets(ctx, &inner.response, brackets_visible, palette);
            self.sync_text_overlay_rect(ctx, inner.response.rect);
        }

        self.apply_text_draft_edits(&text, &style);
        if inert {
            // Nothing behind an overlay may commit or discard the draft.
        } else if cancel {
            self.state.cancel_text_entry();
        } else if place {
            self.state.confirm_text_entry();
        }
        if self.state.texture_dirty {
            ctx.request_repaint();
        }
    }

    fn apply_text_draft_edits(&mut self, text: &str, style: &TextDraftControls) {
        self.state.set_text_entry_text(text);
        self.state.set_font_size(style.font_size);
        self.state.set_text_entry_align(style.align);
        if style.fg_changed {
            self.state
                .set_text_entry_color(from_color32(style.fg_color));
        }
        self.state.set_text_entry_outline_width(style.outline_width);
        if style.outline_changed {
            self.state
                .set_text_entry_outline_color(from_color32(style.outline_color));
        }
    }

    fn sync_text_overlay_rect(&mut self, ctx: &egui::Context, measured: egui::Rect) {
        let prev_size = self
            .text_overlay_rect
            .map_or(egui::vec2(280.0, 180.0), |r| r.size());
        self.text_overlay_rect = Some(measured);
        if measured.width() > 0.0
            && measured.height() > 0.0
            && (measured.size() - prev_size).length_sq() > 1.0
        {
            ctx.request_repaint();
        }
    }

    fn consume_text_enter(ctx: &egui::Context, field_id: egui::Id) -> bool {
        let field_focused = ctx.memory(|m| m.has_focus(field_id));
        let commit_enter = field_focused
            && ctx
                .input(|i| Self::key_down_event(i, crate::state::CONFIRM_CHORD.key, |m| !m.shift));
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                !matches!(
                    event,
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } if *key == crate::state::CONFIRM_CHORD.key
                        && (*repeat || (commit_enter && !modifiers.shift))
                )
            });
        });
        commit_enter
    }
}

struct TextDraftControls {
    font_size: u32,
    align: TextAlign,
    fg_color: egui::Color32,
    fg_changed: bool,
    outline_width: u32,
    outline_color: egui::Color32,
    outline_changed: bool,
}

fn ui_text_style_controls(ui: &mut egui::Ui, style: &mut TextDraftControls) {
    ui.horizontal(|ui| {
        let label = ui.label("Font size:");
        ui.add(
            egui::Slider::new(&mut style.font_size, MIN_FONT_SIZE..=MAX_FONT_SIZE)
                .step_by(f64::from(GLYPH_HEIGHT))
                .suffix(" px"),
        )
        .labelled_by(label.id);
    });
    ui.horizontal(|ui| {
        ui.label("Align:");
        for (candidate, text_label) in [
            (TextAlign::Left, "Left"),
            (TextAlign::Center, "Center"),
            (TextAlign::Right, "Right"),
        ] {
            if ui
                .selectable_label(style.align == candidate, text_label)
                .clicked()
            {
                style.align = candidate;
            }
        }
    });
    ui.horizontal(|ui| {
        let fg_label = ui.label("Text color:");
        style.fg_changed = ui
            .color_edit_button_srgba(&mut style.fg_color)
            .labelled_by(fg_label.id)
            .changed();
        let outline_label = ui.label("Outline:");
        ui.add(
            egui::DragValue::new(&mut style.outline_width)
                .range(0..=MAX_OUTLINE_WIDTH)
                .suffix(" px"),
        )
        .labelled_by(outline_label.id);
        let outline_color_label = ui.label("Outline color:");
        style.outline_changed = ui
            .color_edit_button_srgba(&mut style.outline_color)
            .labelled_by(outline_color_label.id)
            .changed();
    });
}

#[cfg(test)]
mod tests {
    use crust_core::{Color, MAX_FONT_SIZE, Point, Tool};
    use eframe::egui;

    use crate::app::PaintApp;
    use crate::state::{ActiveModal, MAX_ZOOM, PointerButton};

    fn frame(
        ctx: &egui::Context,
        app: &mut PaintApp,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1024.0, 768.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
        output.textures_delta.clear();
        output
    }

    fn key_with(key: egui::Key, ctrl: bool, shift: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                ctrl,
                command: ctrl,
                shift,
                ..Default::default()
            },
        }
    }

    fn key(key: egui::Key) -> egui::Event {
        key_with(key, false, false)
    }

    fn release(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn click(ctx: &egui::Context, app: &mut PaintApp, pos: egui::Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, app, vec![egui::Event::PointerMoved(pos), button(true)]);
        frame(ctx, app, vec![button(false)]);
    }

    fn open_entry_with_text(text: &str) -> (egui::Context, PaintApp, Point) {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        app.state.set_primary_color(Color::RED);
        frame(&ctx, &mut app, vec![key(egui::Key::T)]);
        assert_eq!(app.state.tool, Tool::Text);
        click(&ctx, &mut app, egui::pos2(300.0, 150.0));
        let entry = app.state.text_entry.as_ref().unwrap();
        let origin = entry.origin;
        assert_eq!(app.text_overlay_entry_id, Some(entry.id));
        frame(&ctx, &mut app, vec![egui::Event::Text(text.to_owned())]);
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, text);
        assert!(!app.state.canvas.is_dirty());
        (ctx, app, origin)
    }

    fn count_segments(shapes: &[egui::epaint::ClippedShape]) -> usize {
        fn walk(shape: &egui::Shape) -> usize {
            match shape {
                egui::Shape::Vec(items) => items.iter().map(walk).sum(),
                egui::Shape::LineSegment { .. } | egui::Shape::Path(_) => 1,
                _ => 0,
            }
        }
        shapes.iter().map(|cs| walk(&cs.shape)).sum()
    }

    #[test]
    fn typing_and_enter_rasterize_text_in_the_primary_color() {
        let (ctx, mut app, origin) = open_entry_with_text("Hi");
        frame(&ctx, &mut app, vec![]);
        assert!(app.texture.is_some());

        frame(&ctx, &mut app, vec![key(egui::Key::Enter)]);
        assert!(app.state.text_entry.is_none());
        assert!(app.state.canvas.is_dirty());
        assert_eq!(app.state.history.undo_len(), 1);
        // `H` has a full-height left stem at the origin column.
        assert_eq!(
            app.state.canvas.get_pixel(origin.x, origin.y),
            Some(Color::RED)
        );
        frame(&ctx, &mut app, vec![]);
        assert_eq!(app.text_overlay_entry_id, None);
    }

    #[test]
    fn held_enter_from_the_omni_bar_keeps_the_draft_open_and_focused() {
        let (ctx, mut app, _) = open_entry_with_text("Hi");
        app.state.open_omni_bar();
        frame(&ctx, &mut app, vec![]);
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::Text("zoom in".to_owned())],
        );
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, "Hi");

        // Enter runs the command; the key stays down, so egui reports the next
        // presses as auto-repeats, which must not place the text.
        frame(&ctx, &mut app, vec![key(egui::Key::Enter)]);
        assert_eq!(app.state.modal, ActiveModal::None);
        assert!((app.state.zoom - 2.0).abs() < f32::EPSILON);
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![key(egui::Key::Enter)]);
            assert!(app.state.text_entry.is_some());
        }
        // The last repeat, the release and the next character in one frame:
        // the ignored repeat does not cost the character.
        frame(
            &ctx,
            &mut app,
            vec![
                key(egui::Key::Enter),
                release(egui::Key::Enter),
                egui::Event::Text("!".to_owned()),
            ],
        );
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, "Hi!");
        // A fresh press places the text.
        frame(&ctx, &mut app, vec![key(egui::Key::Enter)]);
        assert!(app.state.text_entry.is_none());
        assert!(app.state.canvas.is_dirty());
    }

    #[test]
    fn dismissing_the_omni_bar_returns_focus_to_the_open_draft() {
        let (ctx, mut app, _) = open_entry_with_text("Hi");
        app.state.open_omni_bar();
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![egui::Event::Text("fill".to_owned())]);
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, "Hi");
        frame(&ctx, &mut app, vec![key(egui::Key::Escape)]);
        assert_eq!(app.state.modal, ActiveModal::None);
        frame(&ctx, &mut app, vec![release(egui::Key::Escape)]);
        frame(&ctx, &mut app, vec![egui::Event::Text("!".to_owned())]);
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, "Hi!");
        assert_eq!(app.state.tool, Tool::Text);

        // Text batched with the Escape that dismisses the palette is not dropped.
        app.state.open_omni_bar();
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![]);
        frame(
            &ctx,
            &mut app,
            vec![
                key(egui::Key::Escape),
                release(egui::Key::Escape),
                egui::Event::Text("?".to_owned()),
            ],
        );
        assert_eq!(app.state.modal, ActiveModal::None);
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, "Hi!?");

        // A modal closing over the draft returns focus the same way.
        app.state.open_about_modal();
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![]);
        assert!(app.state.text_entry.is_some());
        frame(&ctx, &mut app, vec![key(egui::Key::Escape)]);
        assert_eq!(app.state.modal, ActiveModal::None);
        frame(&ctx, &mut app, vec![egui::Event::Text("~".to_owned())]);
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, "Hi!?~");
    }

    #[test]
    fn escape_cancels_the_overlay_without_touching_the_canvas() {
        let (ctx, mut app, _) = open_entry_with_text("Hi");
        frame(&ctx, &mut app, vec![key(egui::Key::Escape)]);
        assert!(app.state.text_entry.is_none());
        assert!(!app.state.canvas.is_dirty());
        assert!(!app.state.history.can_undo());
        assert_eq!(app.state.status_message, "Canceled text");
    }

    #[test]
    fn overlay_sits_below_the_placement_box() {
        let (ctx, mut app, origin) = open_entry_with_text("A");
        let rect = app.canvas_rect.unwrap();
        let pos = app.text_overlay_pos(ctx.content_rect());
        assert!((pos.x - (rect.min.x + f32::from(i16::try_from(origin.x).unwrap()))).abs() < 0.5);
        assert!(pos.y > rect.min.y + f32::from(i16::try_from(origin.y).unwrap()) + 16.0);
        frame(&ctx, &mut app, vec![key(egui::Key::Escape)]);
        assert_eq!(app.text_overlay_pos(ctx.content_rect()), egui::Pos2::ZERO);
    }

    #[test]
    fn clicking_same_pixel_twice_keeps_focus_for_immediate_typing() {
        let (ctx, mut app, origin) = open_entry_with_text("First");
        let first_id = app.state.text_entry.as_ref().unwrap().id;
        click(&ctx, &mut app, egui::pos2(300.0, 150.0));
        let second = app.state.text_entry.as_ref().unwrap();
        assert_eq!(second.origin, origin);
        assert_ne!(second.id, first_id);
        frame(&ctx, &mut app, vec![egui::Event::Text("Second".to_owned())]);
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, "Second");
        assert!(app.state.canvas.is_dirty());
    }

    #[test]
    fn bottom_edge_placement_keeps_overlay_from_overlapping_preview() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        frame(&ctx, &mut app, vec![key(egui::Key::T)]);
        let rect = app.canvas_rect.unwrap();
        let near_bottom = egui::pos2(rect.min.x + 80.0, (rect.max.y - 20.0).min(700.0));
        click(&ctx, &mut app, near_bottom);
        frame(&ctx, &mut app, vec![egui::Event::Text("Edge".to_owned())]);
        frame(&ctx, &mut app, vec![]);

        let placement = app.text_placement_screen_rect().unwrap();
        let overlay_rect = app.text_overlay_rect.unwrap();
        assert!(
            !overlay_rect.intersects(placement),
            "overlay {overlay_rect:?} overlaps placement {placement:?}"
        );
    }

    #[test]
    fn oversized_text_outline_clips_to_visible_viewport() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        app.state.set_tool(Tool::Text);
        app.state.set_font_size(MAX_FONT_SIZE);
        app.state.set_zoom(MAX_ZOOM);
        app.state
            .begin_stroke(Point::new(0, 0), PointerButton::Primary);
        app.state.end_stroke();
        app.state.set_text_entry_text(&"X".repeat(10_000));
        let output = frame(&ctx, &mut app, vec![]);
        let segments = count_segments(&output.shapes);
        assert!(
            segments < 5_000,
            "expected bounded clipped dash segments, got {segments}"
        );
    }

    #[test]
    fn save_and_save_as_shortcuts_commit_while_text_editor_has_focus() {
        let tmp = std::env::temp_dir().join(format!(
            "crust_text_shortcut_save_{}.png",
            std::process::id()
        ));
        let (ctx, mut app, origin) = open_entry_with_text("Save");
        app.state.active_path = Some(tmp.clone());
        frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::ModifiersChanged(egui::Modifiers::COMMAND),
                key_with(egui::Key::S, true, false),
            ],
        );
        assert!(app.state.text_entry.is_none());
        assert!(!app.state.canvas.is_dirty());
        assert_eq!(app.state.history.undo_len(), 1);
        // `S` top stroke starts at column 1 of the glyph (scaled by 2 at default 16 px).
        assert_eq!(
            app.state.canvas.get_pixel(origin.x + 2, origin.y),
            Some(Color::RED)
        );
        std::fs::remove_file(&tmp).unwrap();

        let (ctx2, mut app2, _) = open_entry_with_text("As");
        frame(
            &ctx2,
            &mut app2,
            vec![
                egui::Event::ModifiersChanged(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT),
                key_with(egui::Key::S, true, true),
            ],
        );
        assert!(app2.state.text_entry.is_none());
        assert!(matches!(app2.state.modal, ActiveModal::SaveAsPath { .. }));
    }

    #[test]
    fn palette_and_swap_update_settled_text_preview() {
        let (ctx, mut app, origin) = open_entry_with_text("Hi");
        frame(&ctx, &mut app, vec![]);
        assert!(!app.state.texture_dirty);

        app.state.set_primary_color(Color::BLUE);
        assert!(app.state.texture_dirty);
        frame(&ctx, &mut app, vec![]);
        let blue_rgba = app.state.display_rgba().to_vec();
        let idx = ((usize::try_from(origin.y).unwrap()
            * usize::try_from(app.state.canvas.width()).unwrap())
            + usize::try_from(origin.x).unwrap())
            * 4;
        assert_eq!(&blue_rgba[idx..idx + 4], &Color::BLUE.to_rgba_bytes());

        app.state.swap_colors();
        assert!(app.state.texture_dirty);
        frame(&ctx, &mut app, vec![]);
        assert_eq!(app.state.primary_color, Color::WHITE);
    }

    #[test]
    fn escape_dismissing_omni_bar_and_fresh_enter_same_frame_places_draft() {
        // Escape + auto-repeat Enter (Enter held down while Omni Bar has no match)
        // in the same frame keeps the draft open.
        let (ctx, mut app, _) = open_entry_with_text("Hi");
        app.state.open_omni_bar();
        app.state.set_omni_query("zzzz");
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![key(egui::Key::Enter)]);
        assert!(matches!(app.state.modal, ActiveModal::OmniBar(_)));
        frame(
            &ctx,
            &mut app,
            vec![key(egui::Key::Escape), key(egui::Key::Enter)],
        );
        assert_eq!(app.state.modal, ActiveModal::None);
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, "Hi");
        assert!(!app.state.canvas.is_dirty());

        // Escape + fresh Enter in the same frame places the draft.
        let (ctx, mut app, _) = open_entry_with_text("Hi");
        app.state.open_omni_bar();
        frame(&ctx, &mut app, vec![]);
        frame(
            &ctx,
            &mut app,
            vec![key(egui::Key::Escape), key(egui::Key::Enter)],
        );
        assert_eq!(app.state.modal, ActiveModal::None);
        assert!(app.state.text_entry.is_none());
        assert!(app.state.canvas.is_dirty());
        assert_eq!(app.state.history.undo_len(), 1);

        // Escape + typing + fresh Enter in the same frame commits the typed text.
        let (ctx, mut app, origin) = open_entry_with_text("Hi");
        let mut expected = app.state.canvas.clone();
        expected.draw_text(origin, "Hi!", Color::RED, app.state.font_size);
        app.state.open_omni_bar();
        frame(&ctx, &mut app, vec![]);
        frame(
            &ctx,
            &mut app,
            vec![
                key(egui::Key::Escape),
                egui::Event::Text("!".to_owned()),
                key(egui::Key::Enter),
            ],
        );
        assert_eq!(app.state.modal, ActiveModal::None);
        assert!(app.state.text_entry.is_none());
        assert!(app.state.canvas.is_dirty());
        assert_eq!(app.state.canvas, expected);
    }

    #[test]
    fn enter_before_escape_in_same_frame_keeps_covered_draft_open() {
        let (ctx, mut app, _) = open_entry_with_text("Hi");
        app.state.open_omni_bar();
        app.state.set_omni_query("zzzz");
        frame(&ctx, &mut app, vec![]);
        frame(
            &ctx,
            &mut app,
            vec![key(egui::Key::Enter), key(egui::Key::Escape)],
        );
        assert_eq!(app.state.modal, ActiveModal::None);
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, "Hi");
        assert!(!app.state.canvas.is_dirty());
        assert!(!app.state.history.can_undo());
    }

    #[test]
    fn ime_commit_before_escape_is_dropped_and_post_escape_paste_reaches_draft() {
        // IME commit before Escape must not alter the uncovered text draft.
        let (ctx, mut app, origin) = open_entry_with_text("Hi");
        let mut expected_ime = app.state.canvas.clone();
        expected_ime.draw_text(origin, "Hi", Color::RED, app.state.font_size);
        app.state.open_omni_bar();
        frame(&ctx, &mut app, vec![]);
        frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::Ime(egui::ImeEvent::Commit("NOPE".to_owned())),
                key(egui::Key::Escape),
                key(egui::Key::Enter),
            ],
        );
        assert_eq!(app.state.modal, ActiveModal::None);
        assert!(app.state.text_entry.is_none());
        assert_eq!(app.state.canvas, expected_ime);

        // Desktop clipboard paste batched after Escape reaches the uncovered draft.
        #[cfg(not(target_arch = "wasm32"))]
        {
            #[derive(Debug)]
            struct StaticTextClipboard(&'static str);
            impl crate::clipboard::ImageClipboard for StaticTextClipboard {
                fn get_image(&mut self) -> Result<Option<crust_core::SelectionBuffer>, String> {
                    Ok(None)
                }
                fn set_image(&mut self, _: &crust_core::SelectionBuffer) -> Result<(), String> {
                    Ok(())
                }
                fn get_text(&mut self) -> Result<Option<String>, String> {
                    Ok(Some(self.0.to_owned()))
                }
            }
            let (ctx, mut app, origin) = open_entry_with_text("Hi");
            app.state
                .set_clipboard_backend(Box::new(StaticTextClipboard("!")));
            let mut expected_paste = app.state.canvas.clone();
            expected_paste.draw_text(origin, "Hi!", Color::RED, app.state.font_size);
            app.state.open_omni_bar();
            frame(&ctx, &mut app, vec![]);
            frame(
                &ctx,
                &mut app,
                vec![
                    key(egui::Key::Escape),
                    key_with(egui::Key::V, true, false),
                    key(egui::Key::Enter),
                ],
            );
            assert_eq!(app.state.modal, ActiveModal::None);
            assert!(app.state.text_entry.is_none());
            assert_eq!(app.state.canvas, expected_paste);
        }
    }

    #[test]
    fn document_dialogs_ignore_background_canvas_clicks() {
        let ctx = egui::Context::default();
        let mut app = PaintApp::new();
        frame(&ctx, &mut app, vec![key(egui::Key::T)]);

        app.state.request_new_canvas();
        assert!(matches!(app.state.modal, ActiveModal::NewCanvas { .. }));
        click(&ctx, &mut app, egui::pos2(300.0, 150.0));
        assert!(app.state.text_entry.is_none());

        app.state.close_modal();
        app.state.request_open_path();
        assert!(matches!(app.state.modal, ActiveModal::OpenPath { .. }));
        click(&ctx, &mut app, egui::pos2(300.0, 150.0));
        assert!(app.state.text_entry.is_none());
    }
}
