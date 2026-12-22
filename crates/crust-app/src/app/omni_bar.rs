//! Omni Bar command palette (`Ctrl+K` / `Ctrl+Shift+P`) rendering for [`PaintApp`].

use eframe::egui;

use super::PaintApp;
use super::chrome::mono;
use super::pixel_icons::tool_hotkey;
use crate::state::{ActiveModal, OmniCommand, OmniEntry, ShortcutCommand, omni_matches};
use crate::theme;

/// Width reserved at the right of each row for its shortcut hint.
const HINT_COLUMN_WIDTH: f32 = 96.0;

/// Returns the shortcut hint for `entry`, resolving tools from the canonical bindings.
fn entry_hint(entry: &OmniEntry) -> &'static str {
    match entry.command {
        OmniCommand::Shortcut(ShortcutCommand::SelectTool(tool)) => tool_hotkey(tool),
        _ => entry.hint,
    }
}

/// Renders one command row; the title button and its shortcut hint form one click target.
fn command_row(ui: &mut egui::Ui, entry: &OmniEntry, selected: bool, width: f32) -> egui::Response {
    ui.horizontal(|ui| {
        let (fill, stroke, text) = if selected {
            (theme::SURFACE_HOVER, theme::ACCENT_LAVENDER, theme::TEXT)
        } else {
            (
                egui::Color32::TRANSPARENT,
                egui::Color32::TRANSPARENT,
                theme::TEXT_SECONDARY,
            )
        };
        let button = egui::Button::new(egui::RichText::new(entry.title()).color(text))
            .fill(fill)
            .stroke(egui::Stroke::new(theme::HAIRLINE_WIDTH, stroke))
            .corner_radius(theme::RADIUS_FRAME)
            .min_size(egui::vec2((width - HINT_COLUMN_WIDTH).max(120.0), 0.0));
        let response = ui.add(button);
        let hint = egui::Label::new(mono(entry_hint(entry), 10.5, theme::STEEL))
            .selectable(false)
            .sense(egui::Sense::click());
        response | ui.add(hint)
    })
    .inner
}

impl PaintApp {
    /// Runs an Omni Bar command through the same dispatch path as its shortcut or menu entry.
    ///
    /// `Paste` follows the `Edit -> Paste` menu path: the keyboard path on `wasm32`
    /// skips a paste already delivered by the browser `paste` event of that same
    /// key press, which never applies to a palette command.
    fn run_omni_command(&mut self, command: OmniCommand) {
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
                i.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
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
                                .push_id(entry.title(), |ui| {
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
