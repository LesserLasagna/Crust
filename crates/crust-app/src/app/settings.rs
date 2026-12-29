//! Application `Settings...` (`Ctrl+,`) modal rendering for [`PaintApp`].

use crust_core::Color;
use eframe::egui;

use super::chrome::{add_focus_ring_text_edit, focus_scroll_margin, mono};
use super::{PaintApp, forge_primary_button, forge_secondary_button, to_color32};
use crate::preferences::{
    ChromeDensity, MAX_HISTORY_LIMIT, MAX_PIXEL_GRID_ZOOM, MIN_HISTORY_LIMIT, MIN_PIXEL_GRID_ZOOM,
    UiTheme, WorkspaceLayout, format_hex_rgb, parse_hex_rgb,
};
use crate::state::{
    ActiveModal, COMMANDS, CommandEntry, EXTRA_SHORTCUTS, SettingsDraft, SettingsSection,
};
use crate::theme;

const BG_PRESETS: [(&str, Color); 3] = [
    ("White", Color::WHITE),
    ("Black", Color::BLACK),
    ("Nocturne", Color::rgb(0x13, 0x17, 0x26)),
];

fn section_tab_button(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    if selected {
        forge_primary_button(ui, label)
    } else {
        forge_secondary_button(ui, label)
    }
}

fn render_canvas_section(ui: &mut egui::Ui, draft: &mut SettingsDraft, just_opened: bool) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let mut acted = false;
    ui.label(mono(ui.ctx(), "CANVAS & DEFAULTS", 11.0, palette.spark).strong());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let label = ui.label("Default width (px):");
        let field = add_focus_ring_text_edit(
            ui,
            egui::TextEdit::singleline(&mut draft.width_text).desired_width(90.0),
        )
        .labelled_by(label.id);
        if just_opened {
            field.request_focus();
        }
    });
    ui.horizontal(|ui| {
        let label = ui.label("Default height (px):");
        add_focus_ring_text_edit(
            ui,
            egui::TextEdit::singleline(&mut draft.height_text).desired_width(90.0),
        )
        .labelled_by(label.id);
    });
    ui.horizontal(|ui| {
        let label = ui.label("Default background:");
        add_focus_ring_text_edit(
            ui,
            egui::TextEdit::singleline(&mut draft.background_hex_text).desired_width(90.0),
        )
        .labelled_by(label.id);
        let (swatch, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
        if let Some(parsed) = parse_hex_rgb(&draft.background_hex_text) {
            ui.painter().rect(
                swatch,
                palette.radius_frame,
                to_color32(parsed),
                palette.hairline_stroke(),
                egui::StrokeKind::Inside,
            );
        } else {
            ui.painter().rect(
                swatch,
                palette.radius_frame,
                palette.ground,
                egui::Stroke::new(theme::HAIRLINE_WIDTH, palette.status_error),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                swatch.center(),
                egui::Align2::CENTER_CENTER,
                "?",
                theme::chrome_font_id(ui.ctx(), 11.0),
                palette.status_error,
            );
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (name, color) in BG_PRESETS {
            if forge_secondary_button(ui, name).clicked() {
                draft.background_hex_text = format_hex_rgb(color);
                acted = true;
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let label = ui.label("Default brush size (px):");
        add_focus_ring_text_edit(
            ui,
            egui::TextEdit::singleline(&mut draft.brush_size_text).desired_width(90.0),
        )
        .labelled_by(label.id);
    });
    let grid_cb = ui.checkbox(&mut draft.pixel_grid_default, "Show pixel grid by default");
    acted |= grid_cb.clicked() || grid_cb.changed();
    ui.horizontal_wrapped(|ui| {
        let label = ui.label("Pixel grid min zoom (x):");
        add_focus_ring_text_edit(
            ui,
            egui::TextEdit::singleline(&mut draft.pixel_grid_min_zoom_text).desired_width(80.0),
        )
        .labelled_by(label.id);
        ui.label(mono(
            ui.ctx(),
            format!("({MIN_PIXEL_GRID_ZOOM:.1}..={MAX_PIXEL_GRID_ZOOM:.1})"),
            10.5,
            palette.text_secondary,
        ));
    });
    acted
}

fn render_history_section(
    ui: &mut egui::Ui,
    draft: &mut SettingsDraft,
    undo_len: usize,
    redo_len: usize,
    max_snapshots: usize,
) -> bool {
    let palette = theme::active_palette(ui.ctx());
    ui.label(mono(ui.ctx(), "HISTORY", 11.0, palette.spark).strong());
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let label = ui.label("Max undo/redo snapshots:");
        add_focus_ring_text_edit(
            ui,
            egui::TextEdit::singleline(&mut draft.history_limit_text).desired_width(80.0),
        )
        .labelled_by(label.id);
        ui.label(mono(
            ui.ctx(),
            format!("({MIN_HISTORY_LIMIT}..={MAX_HISTORY_LIMIT})"),
            10.5,
            palette.text_secondary,
        ));
    });
    ui.add_space(4.0);
    let timeline_cb = ui.checkbox(&mut draft.show_history_timeline, "Show history timeline");
    let effects_cb = ui.checkbox(
        &mut draft.history_transition_effects,
        "Highlight changes on undo, redo, and timeline jumps",
    );
    let acted = [timeline_cb, effects_cb]
        .iter()
        .any(|cb| cb.clicked() || cb.changed());
    ui.add_space(4.0);
    let total = undo_len.saturating_add(redo_len);
    ui.label(mono(
        ui.ctx(),
        format!(
            "Current session: Undo {undo_len} · Redo {redo_len} · Total {total}/{max_snapshots}"
        ),
        11.0,
        palette.text_secondary,
    ));
    ui.label(
        egui::RichText::new(
            "Lowering the limit trims only the oldest snapshots immediately; memory usage is \
             also bounded automatically.",
        )
        .color(palette.text_secondary)
        .font(theme::proportional_font_id(ui.ctx(), 11.0)),
    );
    acted
}

fn render_interface_section(ui: &mut egui::Ui, draft: &mut SettingsDraft) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let mut acted = false;
    ui.label(mono(ui.ctx(), "INTERFACE", 11.0, palette.spark).strong());
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label("Theme:");
        for theme in UiTheme::ALL {
            let mut selected = draft.theme;
            let rb = ui.radio_value(&mut selected, theme, theme.label());
            if rb.changed() {
                draft.set_theme(selected);
                acted = true;
            }
            acted |= rb.clicked();
        }
    });
    ui.add_space(2.0);
    ui.label(mono(ui.ctx(), "WORKSPACE LAYOUT", 10.5, palette.spark).strong());
    ui.horizontal_wrapped(|ui| {
        for layout in WorkspaceLayout::ALL {
            let rb = ui.radio_value(&mut draft.workspace_layout, layout, layout.label());
            acted |= rb.clicked() || rb.changed();
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Chrome density:");
        let std_rb = ui.radio_value(
            &mut draft.chrome_density,
            ChromeDensity::Standard,
            "Standard",
        );
        let cmp_rb = ui.radio_value(&mut draft.chrome_density, ChromeDensity::Compact, "Compact");
        acted |= std_rb.clicked() || std_rb.changed() || cmp_rb.clicked() || cmp_rb.changed();
    });
    let hints_cb = ui.checkbox(
        &mut draft.show_shortcut_hints,
        "Show keyboard shortcut hints on tool tiles",
    );
    acted |= hints_cb.clicked() || hints_cb.changed();
    ui.add_space(6.0);
    ui.label(mono(ui.ctx(), "KEYBOARD SHORTCUTS", 11.0, palette.spark).strong());
    ui.add_space(2.0);
    egui::Grid::new("settings_shortcuts_grid")
        .num_columns(2)
        .spacing([12.0, 3.0])
        .show(ui, |ui| {
            // Commands first, then the keys that are not commands, then the tools.
            let (tools, commands): (Vec<&CommandEntry>, Vec<&CommandEntry>) = COMMANDS
                .iter()
                .filter(|entry| !entry.chords.is_empty())
                .partition(|entry| entry.selected_tool().is_some());
            let rows = commands
                .iter()
                .map(|entry| (entry.hint(), entry.label.to_owned()))
                .chain(
                    EXTRA_SHORTCUTS
                        .iter()
                        .map(|extra| (extra.hint(), extra.label.to_owned())),
                )
                .chain(
                    tools
                        .iter()
                        .map(|entry| (entry.hint(), format!("{} tool", entry.label))),
                );
            for (keys, desc) in rows {
                ui.label(mono(ui.ctx(), keys, 10.5, palette.steel));
                ui.label(mono(ui.ctx(), desc, 10.5, palette.text_secondary));
                ui.end_row();
            }
        });
    acted
}

fn render_accessibility_section(ui: &mut egui::Ui, draft: &mut SettingsDraft) -> bool {
    let ctx = ui.ctx().clone();
    let palette = theme::active_palette(&ctx);
    let mut acted = false;
    ui.label(mono(&ctx, "ACCESSIBILITY", 11.0, palette.spark).strong());
    ui.add_space(4.0);
    let mut master = draft.accessible_ui_mode;
    let master_cb = ui.checkbox(&mut master, "Accessible UI mode (WCAG AAA high contrast)");
    if master_cb.changed() {
        draft.set_accessible_ui_mode(master);
        acted = true;
    }
    acted |= master_cb.clicked();
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.label("AAA theme polarity:");
        for theme in UiTheme::ALL.into_iter().filter(|t| t.is_a11y()) {
            let rb = ui.radio_value(&mut draft.theme, theme, theme.label());
            acted |= rb.clicked() || rb.changed();
        }
    });
    ui.add_space(4.0);
    ui.label(mono(&ctx, "GRANULAR OVERRIDES", 10.5, palette.spark).strong());
    if draft.accessible_ui_mode {
        for label in [
            "Readable sans font (minimum 12px)",
            "Large pointer & touch targets (minimum 28×28px)",
            "Static 2px focus rings & reduced flash overlays",
        ] {
            let mut checked = true;
            ui.add_enabled(false, egui::Checkbox::new(&mut checked, label));
        }
        ui.label(
            egui::RichText::new("Enabled by Accessible UI mode above.")
                .font(theme::proportional_font_id(&ctx, 10.5))
                .color(palette.text_secondary),
        );
    } else {
        let sans_cb = ui.checkbox(
            &mut draft.readable_sans_font,
            "Readable sans font (minimum 12px)",
        );
        let targets_cb = ui.checkbox(
            &mut draft.large_targets,
            "Large pointer & touch targets (minimum 28×28px)",
        );
        let focus_cb = ui.checkbox(
            &mut draft.strong_focus_and_reduced_flash,
            "Static 2px focus rings & reduced flash overlays",
        );
        acted |= [sans_cb, targets_cb, focus_cb]
            .iter()
            .any(|cb| cb.clicked() || cb.changed());
    }
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(
            "Bundled offline proportional sans is used when readable sans is enabled. \
             Changes preview live and revert on Cancel or Escape.",
        )
        .font(theme::proportional_font_id(&ctx, 11.0))
        .color(palette.text_secondary),
    );
    acted
}

fn render_privacy_section(ui: &mut egui::Ui, draft: &mut SettingsDraft) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let mut acted = false;
    ui.label(mono(ui.ctx(), "PRIVACY & TELEMETRY", 11.0, palette.spark).strong());
    ui.add_space(4.0);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let cb = ui.checkbox(
            &mut draft.telemetry_opt_in,
            "Opt in to content-free remote telemetry (takes effect on restart)",
        );
        acted |= cb.clicked() || cb.changed();
        let env_override =
            crate::telemetry::Config::env_consent_override_os(|key| std::env::var_os(key));
        if let Some(enabled) = env_override {
            let status = if enabled {
                "Environment override active: CRUST_TELEMETRY=1 (enabled)"
            } else {
                "Environment override active: CRUST_TELEMETRY overrides telemetry OFF"
            };
            ui.label(mono(ui.ctx(), status, 11.0, palette.status_waiting));
        }
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(
                "Telemetry is off by default and requires explicit opt-in plus configured \
                 collector credentials. Crust never sends pixels, filenames, or local paths \
                 (see PRIVACY.md).",
            )
            .color(palette.text_secondary)
            .font(theme::proportional_font_id(ui.ctx(), 11.0)),
        );
    }
    #[cfg(target_arch = "wasm32")]
    {
        let mut disabled = false;
        ui.add_enabled(
            false,
            egui::Checkbox::new(&mut disabled, "Remote telemetry (disabled on WebAssembly)"),
        );
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(
                "Web builds run 100% client-side with zero outbound telemetry or analytics \
                 beacons (strict connect-src 'self'). Preferences stay in browser localStorage.",
            )
            .color(palette.text_secondary)
            .font(theme::proportional_font_id(ui.ctx(), 11.0)),
        );
    }
    ui.add_space(8.0);
    ui.label(mono(ui.ctx(), "UPDATES", 11.0, palette.spark).strong());
    ui.add_space(4.0);
    let update_cb = ui.checkbox(
        &mut draft.auto_update,
        "Notify when a new version is available",
    );
    acted |= update_cb.clicked() || update_cb.changed();
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(
            "Desktop checks GitHub Releases only when opted in (off by default). \
             WebAssembly checks same-origin /version.json only (zero third-party requests).",
        )
        .color(palette.text_secondary)
        .font(theme::proportional_font_id(ui.ctx(), 11.0)),
    );
    acted
}

impl PaintApp {
    /// Renders the body of the `Settings...` modal dialog.
    /// Returns `true` when an interactive control inside the body handled the frame's click or Enter.
    pub(super) fn ui_settings_modal_body(&mut self, ui: &mut egui::Ui, just_opened: bool) -> bool {
        let undo_len = self.state.history.undo_len();
        let redo_len = self.state.history.redo_len();
        let max_snapshots = self.state.history.max_snapshots();
        let viewport = ui.ctx().content_rect();
        let max_width = (viewport.width() - 32.0).clamp(240.0, 460.0);
        let max_scroll_height = (viewport.height() - 160.0).clamp(120.0, 360.0);
        let mut selected_section = None;
        let mut body_acted = false;

        if let ActiveModal::Settings(draft) = &mut self.state.modal {
            ui.set_max_width(max_width);
            ui.horizontal_wrapped(|ui| {
                for section in SettingsSection::ALL {
                    let is_selected = draft.section == section;
                    if section_tab_button(ui, section.label(), is_selected).clicked() {
                        selected_section = Some(section);
                        body_acted = true;
                    }
                }
            });
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            egui::ScrollArea::vertical()
                .id_salt(("settings_section_scroll", draft.section as u8))
                .max_height(max_scroll_height)
                .content_margin(focus_scroll_margin(ui.ctx()))
                .animated(false)
                .show(ui, |ui| {
                    ui.set_max_width(max_width);
                    match draft.section {
                        SettingsSection::Canvas => {
                            body_acted |= render_canvas_section(ui, draft, just_opened);
                        }
                        SettingsSection::History => {
                            body_acted |= render_history_section(
                                ui,
                                draft,
                                undo_len,
                                redo_len,
                                max_snapshots,
                            );
                        }
                        SettingsSection::Interface => {
                            body_acted |= render_interface_section(ui, draft);
                        }
                        SettingsSection::Accessibility => {
                            body_acted |= render_accessibility_section(ui, draft);
                        }
                        SettingsSection::Privacy => {
                            body_acted |= render_privacy_section(ui, draft);
                        }
                    }
                });

            if let Some(msg) = &draft.error {
                ui.add_space(6.0);
                let palette = theme::active_palette(ui.ctx());
                ui.colored_label(palette.status_error, msg.as_str());
            }
            ui.add_space(8.0);
        }

        if let Some(section) = selected_section {
            self.state.set_settings_section(section);
            ui.ctx().request_repaint();
        }
        body_acted
    }
}
