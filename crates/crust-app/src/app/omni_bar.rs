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

/// Renders one command row and returns the response of its button.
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
        ui.label(mono(entry_hint(entry), 10.5, theme::STEEL));
        response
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

    /// Renders the Omni Bar overlay: a focused search field over the filtered
    /// command list, navigated with `Up` / `Down` and executed with `Enter` or a click.
    pub(super) fn ui_omni_bar(&mut self, ctx: &egui::Context, just_opened: bool) {
        let (up, down, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                !just_opened && i.key_pressed(egui::Key::Enter),
            )
        });
        if up != down {
            self.state.move_omni_selection(down);
        }
        let ActiveModal::OmniBar(draft) = &self.state.modal else {
            return;
        };
        let mut query = draft.query.clone();
        let mut selected = draft.selected;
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
                            .desired_width(f32::INFINITY),
                    )
                    .labelled_by(label.id);
                if !field.has_focus() {
                    field.request_focus();
                }
                let edited = field.changed();
                if edited {
                    selected = 0;
                }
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
                            let row = command_row(ui, entry, is_selected, width);
                            if is_selected && (up || down || edited) {
                                row.scroll_to_me(None);
                            }
                            if row.clicked() {
                                clicked = Some(entry.command);
                            }
                        }
                    });
            });

        if let Some(command) = clicked {
            self.state.close_modal();
            self.run_omni_command(command);
            return;
        }
        if let ActiveModal::OmniBar(draft) = &self.state.modal
            && draft.query != query
        {
            self.state.set_omni_query(&query);
        }
        if enter {
            if let Some(command) = self.state.take_omni_selection() {
                self.run_omni_command(command);
            }
        } else if !just_opened && window.is_some_and(|inner| inner.response.clicked_elsewhere()) {
            self.state.close_modal();
        }
    }
}
