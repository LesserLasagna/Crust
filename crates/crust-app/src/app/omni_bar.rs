//! Omni Bar command palette (`Ctrl+K` / `Ctrl+Shift+P`) rendering for [`PaintApp`].

use eframe::egui;

use super::PaintApp;
use super::chrome::mono;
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
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (fill, stroke, text) = if selected {
            (theme::SURFACE_HOVER, theme::ACCENT_LAVENDER, theme::TEXT)
        } else {
            (
                egui::Color32::TRANSPARENT,
                egui::Color32::TRANSPARENT,
                theme::TEXT_SECONDARY,
            )
        };
        // The hint column grows for a hint wider than the default, so the text
        // always sits inside the row's click target.
        let galley = ui.painter().layout_no_wrap(
            entry.hint.to_owned(),
            egui::FontId::monospace(10.5),
            theme::STEEL,
        );
        let hint_width = (galley.size().x + HINT_PADDING + HINT_PADDING).max(HINT_COLUMN_WIDTH);
        let button = egui::Button::new(egui::RichText::new(entry.title()).color(text))
            .fill(fill)
            .stroke(egui::Stroke::new(theme::HAIRLINE_WIDTH, stroke))
            .corner_radius(theme::RADIUS_FRAME)
            .min_size(egui::vec2((width - hint_width).max(120.0), 0.0));
        let response = ui.add(button);
        let hint_size = egui::vec2(ui.available_width().max(hint_width), response.rect.height());
        let (rect, hint) = ui.allocate_exact_size(hint_size, egui::Sense::click());
        if !entry.hint.is_empty() {
            hint.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, entry.hint));
        }
        ui.painter().galley(
            egui::pos2(
                rect.left() + HINT_PADDING,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            theme::STEEL,
        );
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
        let width = (viewport.width() - 48.0).clamp(220.0, 420.0);
        let list_height = (viewport.height() - 220.0).clamp(96.0, 300.0);
        let mut clicked = None;

        let window = egui::Window::new("Command Palette")
            .title_bar(false)
            .frame(theme::modal_frame())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 72.0])
            .show(ctx, |ui| {
                ui.set_width(width);
                let label = ui.label(mono("COMMAND PALETTE", 11.0, theme::SPARK).strong());
                let field = ui
                    .add(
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
                    ui.label(mono("No matching commands", 11.0, theme::TEXT_SECONDARY));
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
