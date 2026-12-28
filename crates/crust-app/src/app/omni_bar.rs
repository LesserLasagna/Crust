//! Omni Bar command palette (`Ctrl+K` / `Ctrl+Shift+P`) rendering for [`PaintApp`].

use eframe::egui;

use super::PaintApp;
use super::chrome::{add_focus_ring_text_edit, mono};
use crate::state::{ActiveModal, CommandEntry, OmniCommand, ShortcutCommand, omni_matches};
use crate::theme;

/// Least width reserved at the right of each row for its shortcut hint.
const HINT_COLUMN_WIDTH: f32 = 96.0;
/// Space between a row title and the text of its shortcut hint.
const HINT_PADDING: f32 = 8.0;

/// Renders one command row: the title button and its shortcut hint touch, so the
/// whole row width is one click target.
fn command_row(
    ui: &mut egui::Ui,
    entry: &CommandEntry,
    selected: bool,
    width: f32,
) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let a11y = theme::active_a11y(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (fill, stroke, text) = if selected {
            (palette.surface_hover, palette.accent_lavender, palette.text)
        } else {
            (
                egui::Color32::TRANSPARENT,
                egui::Color32::TRANSPARENT,
                palette.text_secondary,
            )
        };
        let hint_text = entry.hint();
        let row_width = ui.available_width().min(width).max(0.0);
        // The hint column grows for wide hints while staying bounded inside the row.
        let galley = ui.painter().layout_no_wrap(
            hint_text.clone(),
            theme::chrome_font_id(ui.ctx(), 10.5),
            palette.steel,
        );
        let min_title_width = 64.0_f32.min(row_width * 0.5);
        let desired_hint = if hint_text.is_empty() {
            HINT_COLUMN_WIDTH.min(row_width * 0.35)
        } else {
            (galley.size().x + HINT_PADDING + HINT_PADDING).max(HINT_COLUMN_WIDTH)
        };
        let hint_width = desired_hint.min((row_width - min_title_width).max(0.0));
        let title_width = (row_width - hint_width).max(0.0);
        let button = egui::Button::new(egui::RichText::new(entry.title()).color(text))
            .truncate()
            .fill(fill)
            .stroke(egui::Stroke::new(theme::HAIRLINE_WIDTH, stroke))
            .corner_radius(palette.radius_frame);
        let response = ui.add_sized(
            egui::vec2(title_width, ui.spacing().interact_size.y),
            button,
        );
        let actual_hint_width = (row_width - response.rect.width()).max(0.0);
        let hint_size = egui::vec2(actual_hint_width, response.rect.height());
        let (rect, hint) = ui.allocate_exact_size(hint_size, egui::Sense::click());
        if !hint_text.is_empty() {
            hint.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Label, true, hint_text.as_str())
            });
        }
        ui.painter_at(rect).galley(
            egui::pos2(
                rect.left() + HINT_PADDING,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            palette.steel,
        );
        if response.has_focus() || hint.has_focus() {
            theme::paint_focus_ring(ui.painter(), response.rect.union(rect), palette, a11y);
        }
        response | hint
    })
    .inner
}

/// Removes this frame's presses of `key` made without any modifier and returns
/// how many there were. Presses with a modifier stay for the search field.
fn take_plain_presses(input: &mut egui::InputState, key: egui::Key) -> usize {
    let before = input.events.len();
    input.events.retain(|event| {
        !matches!(
            event,
            egui::Event::Key {
                key: pressed_key,
                pressed: true,
                modifiers,
                ..
            } if *pressed_key == key && modifiers.is_none()
        )
    });
    before - input.events.len()
}

impl PaintApp {
    /// Runs a command chosen from the Omni Bar or a menu through the same dispatch path as its shortcut.
    ///
    /// `Paste` follows the `Edit -> Paste` menu path: the keyboard path on `wasm32`
    /// skips a paste already delivered by the browser `paste` event of that same
    /// key press, which never applies to a palette command.
    pub(super) fn run_omni_command(&mut self, command: OmniCommand) {
        match command {
            OmniCommand::Shortcut(shortcut) if shortcut != ShortcutCommand::Paste => {
                self.dispatch_shortcut(shortcut);
            }
            other => self.state.run_omni_command(other),
        }
    }

    /// Highlighted row index of the open Omni Bar (`0` when it is closed).
    const fn omni_selected(&self) -> usize {
        match &self.state.modal {
            ActiveModal::OmniBar(draft) => draft.selected,
            _ => 0,
        }
    }

    /// Renders the Omni Bar overlay: a focus-locked search field over the filtered
    /// command list, navigated with `Up` / `Down` and executed with `Enter` or a click.
    pub(super) fn ui_omni_bar(&mut self, ctx: &egui::Context, just_opened: bool) {
        let (ups, downs) = ctx.input_mut(|i| {
            (
                take_plain_presses(i, egui::Key::ArrowUp),
                take_plain_presses(i, egui::Key::ArrowDown),
            )
        });
        let enter = !just_opened && ctx.input(Self::fresh_enter_pressed);
        let ActiveModal::OmniBar(draft) = &self.state.modal else {
            return;
        };
        let mut query = draft.query.clone();
        let viewport = ctx.content_rect();
        let max_width = (viewport.width() - 32.0).max(160.0);
        let width = (viewport.width() - 48.0).clamp(160.0, 420.0).min(max_width);
        let list_height = (viewport.height() - 220.0).clamp(96.0, 300.0);
        let mut clicked = None;

        let palette = theme::active_palette(ctx);
        let mut brackets_visible = false;
        let window = egui::Window::new("Command Palette")
            .title_bar(false)
            .frame(palette.modal_frame())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 72.0])
            .show(ctx, |ui| {
                brackets_visible = !ui.is_sizing_pass() && ui.is_visible();
                ui.set_width(width);
                let label =
                    ui.label(mono(ui.ctx(), "COMMAND PALETTE", 11.0, palette.spark).strong());
                let field = add_focus_ring_text_edit(
                    ui,
                    egui::TextEdit::singleline(&mut query)
                        .hint_text("Type a command...")
                        .lock_focus(true)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(label.id);
                if !field.has_focus() {
                    field.request_focus();
                }
                // Apply this frame's typing before its navigation so a batched
                // "last character, then Down" highlights within the new results.
                let edited = field.changed();
                if edited {
                    self.state.set_omni_query(&query);
                }
                for _ in 0..ups.abs_diff(downs) {
                    self.state.move_omni_selection(downs > ups);
                }
                let selected = self.omni_selected();
                let reveal = just_opened || edited || ups != downs;
                let matches = omni_matches(&query);
                ui.add_space(6.0);
                if matches.is_empty() {
                    ui.label(mono(
                        ui.ctx(),
                        "No matching commands",
                        11.0,
                        palette.text_secondary,
                    ));
                }
                egui::ScrollArea::vertical()
                    .max_height(list_height)
                    .show(ui, |ui| {
                        for (index, entry) in matches.iter().enumerate() {
                            let is_selected = index == selected;
                            // Key rows by command so a click pending across a
                            // query edit cannot land on whichever row took its place.
                            let row = ui
                                .push_id((entry.category, entry.label), |ui| {
                                    command_row(ui, entry, is_selected, width)
                                })
                                .inner;
                            if is_selected && reveal {
                                row.scroll_to_me(None);
                            }
                            if row.clicked() {
                                clicked = Some(entry.command);
                            }
                        }
                    });
            });
        if let Some(inner) = &window {
            theme::paint_window_brackets(ctx, &inner.response, brackets_visible, palette);
        }

        if let Some(command) = clicked {
            self.state.close_omni_bar();
            self.run_omni_command(command);
        } else if enter {
            if let Some(command) = self.state.take_omni_selection() {
                self.run_omni_command(command);
            }
        } else if !just_opened && window.is_some_and(|inner| inner.response.clicked_elsewhere()) {
            self.state.close_omni_bar();
        }
    }
}

#[cfg(test)]
mod tests {
    use crust_core::Tool;
    use eframe::egui;

    use crate::app::PaintApp;
    use crate::state::{ActiveModal, ShortcutCommand, omni_matches};

    use super::command_row;

    fn frame_with(
        ctx: &egui::Context,
        app: &mut PaintApp,
        size: egui::Vec2,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size)),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
        output.textures_delta.clear();
        output
    }

    fn key_event(key: egui::Key, ctrl: bool, shift: bool, alt: bool) -> egui::Event {
        let modifiers = egui::Modifiers {
            ctrl,
            command: ctrl,
            shift,
            alt,
            ..Default::default()
        };
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn click_at(ctx: &egui::Context, app: &mut PaintApp, size: egui::Vec2, pos: egui::Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame_with(
            ctx,
            app,
            size,
            vec![egui::Event::PointerMoved(pos), button(true)],
        );
        frame_with(ctx, app, size, vec![button(false)]);
    }

    #[test]
    fn narrow_viewport_fits_every_omni_bar_row_without_overflow() {
        let ctx = egui::Context::default();
        let size = egui::vec2(250.0, 600.0);
        let entry = omni_matches("redo")
            .into_iter()
            .find(|e| e.label == "Redo")
            .expect("Redo entry exists");

        // Directly verify row geometry for every command at narrow width (202 pt).
        let row_width = 202.0;
        let mut row_bounds = Vec::new();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size)),
                ..Default::default()
            },
            |ui| {
                ui.set_width(row_width);
                for candidate in omni_matches("") {
                    let resp = command_row(ui, candidate, candidate.label == "Redo", row_width);
                    row_bounds.push((candidate.label, resp.rect));
                }
            },
        );
        out.textures_delta.clear();
        for (label, rect) in row_bounds {
            assert!(
                rect.width() <= row_width + 0.5,
                "{label} overflowed row width: {} > {row_width}",
                rect.width()
            );
            assert!(
                rect.right() <= size.x,
                "{label} overflowed viewport right edge: {} > {}",
                rect.right(),
                size.x
            );
        }

        // Also confirm full rendered Omni Bar containing Redo stays inside 250 pt viewport.
        let mut app = PaintApp::new();
        app.state.open_omni_bar();
        app.state.set_omni_query("redo");
        let output = frame_with(&ctx, &mut app, size, vec![]);
        let mut saw_redo = false;
        for clipped in &output.shapes {
            if let egui::Shape::Text(text) = &clipped.shape
                && text.galley.text().contains("Redo")
            {
                saw_redo = true;
                assert!(
                    clipped.clip_rect.right() <= size.x + 0.5,
                    "Redo text clip rect overflowed narrow viewport: {:?}",
                    clipped.clip_rect
                );
            }
        }
        assert!(saw_redo, "expected Redo row to render");
        assert_eq!(entry.hint(), "Ctrl+Y / Ctrl+Shift+Z");
    }

    #[test]
    fn command_row_title_and_hint_are_flush_with_zero_gap_and_full_row_clicks() {
        let ctx = egui::Context::default();
        let size = egui::vec2(800.0, 600.0);
        let entry = omni_matches("redo")
            .into_iter()
            .find(|e| e.label == "Redo")
            .expect("Redo entry exists");

        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size)),
                ..Default::default()
            },
            |ui| {
                ui.set_width(360.0);
                let _ = command_row(ui, entry, true, 360.0);
            },
        );
        output.textures_delta.clear();
        let hover_fill = crate::theme::active_palette(&ctx).surface_hover;
        let title_rect = output
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.fill == hover_fill && r.rect.width() > 40.0 => {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("title button rect rendered");
        let hint_text_rect = output
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "Ctrl+Y / Ctrl+Shift+Z" => {
                    Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
                }
                _ => None,
            })
            .expect("hint text rendered");

        // Hint text starts immediately after the button edge with only HINT_PADDING.
        assert!(
            ((hint_text_rect.left() - super::HINT_PADDING) - title_rect.right()).abs() < 0.5,
            "gap between title right ({}) and hint start ({})",
            title_rect.right(),
            hint_text_rect.left() - super::HINT_PADDING
        );

        // Clicking the boundary, the hint text, and the far right of the row runs Redo.
        for x_offset in [
            0.0,
            12.0,
            hint_text_rect.width() * 0.5,
            hint_text_rect.width(),
        ] {
            let mut app = PaintApp::new();
            app.state.clear_canvas();
            assert!(app.state.undo());
            assert!(app.state.history.can_redo());
            app.state.open_omni_bar();
            app.state.set_omni_query("redo");
            let out = frame_with(&ctx, &mut app, size, vec![]);
            let live_title = out
                .shapes
                .iter()
                .find_map(|c| match &c.shape {
                    egui::Shape::Rect(r) if r.fill == hover_fill && r.rect.width() > 40.0 => {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .expect("selected Redo title rect");
            let pos = egui::pos2(live_title.right() + x_offset, live_title.center().y);
            click_at(&ctx, &mut app, size, pos);
            assert_eq!(app.state.modal, ActiveModal::None);
            assert!(!app.state.history.can_redo(), "click at +{x_offset} missed");
        }
    }

    fn release_key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn global_chords_follow_event_order_and_reject_alt_and_mismatched_shift() {
        let ctx = egui::Context::default();
        let size = egui::vec2(800.0, 600.0);
        let mut app = PaintApp::new();
        frame_with(&ctx, &mut app, size, vec![]);

        // Plain G before Ctrl pressed in the same frame selects Fill, not pixel grid.
        frame_with(
            &ctx,
            &mut app,
            size,
            vec![
                key_event(egui::Key::G, false, false, false),
                egui::Event::ModifiersChanged(egui::Modifiers::COMMAND),
            ],
        );
        assert_eq!(app.state.tool, Tool::Fill);
        assert!(!app.state.show_pixel_grid);

        // Ctrl+Z before Ctrl+G in the same frame runs Undo, not pixel grid.
        app.state.clear_canvas();
        assert!(app.state.history.can_undo());
        frame_with(
            &ctx,
            &mut app,
            size,
            vec![
                key_event(egui::Key::Z, true, false, false),
                key_event(egui::Key::G, true, false, false),
            ],
        );
        assert!(!app.state.history.can_undo());
        assert!(!app.state.show_pixel_grid);

        // Ctrl+K before Ctrl+G in the same frame opens Omni Bar, not pixel grid.
        frame_with(
            &ctx,
            &mut app,
            size,
            vec![
                key_event(egui::Key::K, true, false, false),
                key_event(egui::Key::G, true, false, false),
            ],
        );
        assert!(matches!(app.state.modal, ActiveModal::OmniBar(_)));
        assert!(!app.state.show_pixel_grid);
        app.state.close_omni_bar();

        // Ctrl+Alt+* and Alt+* never trigger shortcuts; mismatched Shift rejects exact chords.
        app.state.clear_canvas();
        for event in [
            key_event(egui::Key::G, true, false, true),
            key_event(egui::Key::Comma, true, false, true),
            key_event(egui::Key::K, true, false, true),
            key_event(egui::Key::S, true, false, true),
            key_event(egui::Key::Z, true, false, true),
            key_event(egui::Key::B, false, false, true),
            key_event(egui::Key::K, true, true, false),
            key_event(egui::Key::P, true, false, false),
        ] {
            frame_with(&ctx, &mut app, size, vec![event]);
            assert!(!app.state.show_pixel_grid);
            assert_eq!(app.state.modal, ActiveModal::None);
            assert_eq!(app.state.tool, Tool::Fill);
            assert!(app.state.history.can_undo());
        }

        // Release P before testing Ctrl+Shift+P so egui does not mark it as a repeat.
        frame_with(&ctx, &mut app, size, vec![release_key(egui::Key::P)]);
        frame_with(
            &ctx,
            &mut app,
            size,
            vec![key_event(egui::Key::P, true, true, false)],
        );
        assert!(matches!(app.state.modal, ActiveModal::OmniBar(_)));
    }

    #[test]
    fn global_chords_work_when_non_text_widget_has_focus_and_ignore_ctrl_alt() {
        let ctx = egui::Context::default();
        let size = egui::vec2(800.0, 600.0);
        let app = PaintApp::new();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size)),
                events: vec![
                    key_event(egui::Key::G, true, false, true),
                    key_event(egui::Key::K, true, false, false),
                    key_event(egui::Key::G, true, false, false),
                ],
                ..Default::default()
            },
            |ui| {
                ui.ctx().input(|i| {
                    assert_eq!(
                        app.shortcut_from_input(i, true, false),
                        Some(ShortcutCommand::OpenOmniBar)
                    );
                });
            },
        );
        out.textures_delta.clear();
    }

    #[test]
    fn undo_and_redo_chords_work_when_non_text_widget_has_focus_but_not_in_text_edit() {
        let ctx = egui::Context::default();
        let size = egui::vec2(800.0, 600.0);
        let app = PaintApp::new();
        for (key, shift, expected) in [
            (egui::Key::Z, false, ShortcutCommand::Undo),
            (egui::Key::Y, false, ShortcutCommand::Redo),
            (egui::Key::Z, true, ShortcutCommand::Redo),
        ] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size)),
                    events: vec![key_event(key, true, shift, false)],
                    ..Default::default()
                },
                |ui| {
                    ui.ctx().input(|i| {
                        assert_eq!(app.shortcut_from_input(i, true, false), Some(expected));
                        assert_eq!(app.shortcut_from_input(i, true, true), None);
                    });
                },
            );
            out.textures_delta.clear();
        }
    }

    #[test]
    fn bracket_brush_shortcuts_follow_event_modifiers_and_preserve_repeat() {
        let ctx = egui::Context::default();
        let size = egui::vec2(800.0, 600.0);
        let mut app = PaintApp::new();
        let initial = app.state.style.size;

        // Alt+] followed by Alt release in one frame must NOT change brush size.
        frame_with(
            &ctx,
            &mut app,
            size,
            vec![
                key_event(egui::Key::CloseBracket, false, false, true),
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            ],
        );
        assert_eq!(app.state.style.size, initial);

        // Bare ] followed by Alt activation in one frame DOES increase brush size.
        frame_with(
            &ctx,
            &mut app,
            size,
            vec![release_key(egui::Key::CloseBracket)],
        );
        frame_with(
            &ctx,
            &mut app,
            size,
            vec![
                key_event(egui::Key::CloseBracket, false, false, false),
                egui::Event::ModifiersChanged(egui::Modifiers::ALT),
            ],
        );
        assert!(app.state.style.size > initial);
        let after_one = app.state.style.size;

        // Auto-repeat ] continues increasing brush size.
        frame_with(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                key_event(egui::Key::CloseBracket, false, false, false),
            ],
        );
        assert!(app.state.style.size > after_one);
    }
}
