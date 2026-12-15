//! Positioned `Place Text` overlay for the Text tool: text field, font size, and actions.

use crust_core::{GLYPH_HEIGHT, MAX_FONT_SIZE, MIN_FONT_SIZE};
use eframe::egui;

use super::{PaintApp, forge_primary_button, forge_secondary_button};
use crate::theme;

/// Gap in screen points between the placement box and the overlay window.
const OVERLAY_GAP: f32 = 8.0;

impl PaintApp {
    /// Returns the screen position just below the text placement box.
    fn text_overlay_pos(&self) -> egui::Pos2 {
        let (Some(rect), Some((x, y, _, height))) =
            (self.canvas_rect, self.state.text_entry_outline_rect())
        else {
            return egui::Pos2::ZERO;
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "canvas coordinates are mapped from f32 pointer positions within ±1e8"
        )]
        let (left, bottom) = (x as f32, (y + i64::from(height)) as f32);
        egui::pos2(
            left.mul_add(self.state.zoom, rect.min.x),
            bottom.mul_add(self.state.zoom, rect.min.y) + OVERLAY_GAP,
        )
    }

    /// Shows the `Place Text` overlay while a text entry is open and applies its edits.
    pub(super) fn ui_text_overlay(&mut self, ctx: &egui::Context) {
        let Some(entry) = &self.state.text_entry else {
            self.text_overlay_origin = None;
            return;
        };
        let just_opened = self.text_overlay_origin != Some(entry.origin);
        self.text_overlay_origin = Some(entry.origin);
        let mut text = entry.text.clone();
        let mut font_size = self.state.font_size;
        let mut place = false;
        let mut cancel = false;

        egui::Window::new("Place Text")
            .frame(theme::modal_frame())
            .collapsible(false)
            .resizable(false)
            .fixed_pos(self.text_overlay_pos())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let label = ui.label("Text:");
                    let field = ui.text_edit_singleline(&mut text).labelled_by(label.id);
                    if just_opened {
                        field.request_focus();
                    }
                    place = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                });
                ui.horizontal(|ui| {
                    let label = ui.label("Font size:");
                    ui.add(
                        egui::Slider::new(&mut font_size, MIN_FONT_SIZE..=MAX_FONT_SIZE)
                            .step_by(f64::from(GLYPH_HEIGHT))
                            .suffix(" px"),
                    )
                    .labelled_by(label.id);
                });
                ui.horizontal(|ui| {
                    place |= forge_primary_button(ui, "Place").clicked();
                    cancel = forge_secondary_button(ui, "Cancel").clicked();
                });
            });

        self.state.set_text_entry_text(&text);
        self.state.set_font_size(font_size);
        if cancel {
            self.state.cancel_text_entry();
        } else if place {
            self.state.confirm_text_entry();
        }
        if self.state.texture_dirty {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use crust_core::{Color, Point, Tool};
    use eframe::egui;

    use crate::app::PaintApp;

    fn frame(ctx: &egui::Context, app: &mut PaintApp, events: Vec<egui::Event>) {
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
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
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
        let origin = app.state.text_entry.as_ref().unwrap().origin;
        assert_eq!(app.text_overlay_origin, Some(origin));
        frame(&ctx, &mut app, vec![egui::Event::Text(text.to_owned())]);
        assert_eq!(app.state.text_entry.as_ref().unwrap().text, text);
        assert!(!app.state.canvas.is_dirty());
        (ctx, app, origin)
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
        assert_eq!(app.text_overlay_origin, None);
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
        let pos = app.text_overlay_pos();
        assert!((pos.x - (rect.min.x + f32::from(i16::try_from(origin.x).unwrap()))).abs() < 0.5);
        assert!(pos.y > rect.min.y + f32::from(i16::try_from(origin.y).unwrap()) + 16.0);
        frame(&ctx, &mut app, vec![key(egui::Key::Escape)]);
        assert_eq!(app.text_overlay_pos(), egui::Pos2::ZERO);
    }
}
