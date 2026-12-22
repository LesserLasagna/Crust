//! Application `Settings...` (`Ctrl+,`) modal rendering for [`PaintApp`].

use crust_core::Color;
use eframe::egui;

use super::chrome::mono;
use super::{PaintApp, forge_primary_button, forge_secondary_button, to_color32};
use crate::preferences::{ChromeDensity, format_hex_rgb, parse_hex_rgb};
use crate::state::{ActiveModal, SettingsDraft, SettingsSection};
use crate::theme;

const SHORTCUT_REFERENCE: [(&str, &str); 12] = [
    ("Ctrl+N / Ctrl+O", "New / Open PNG"),
    ("Ctrl+S / Ctrl+Shift+S", "Save / Save As"),
    ("Ctrl+Z / Ctrl+Y", "Undo / Redo"),
    ("Ctrl+X / C / V", "Cut / Copy / Paste"),
    ("Ctrl+=", "Zoom In"),
    ("Ctrl+- / Ctrl+0", "Zoom Out / 100%"),
    ("Ctrl+G", "Toggle Pixel Grid"),
    ("Ctrl+,", "Open Settings"),
    (
        "S / B / E / G / T",
        "Select / Pencil / Eraser / Fill / Text",
    ),
    ("L / R / O / I", "Line / Rect / Ellipse / Eyedropper"),
    ("[ / ]", "Decrease / Increase Brush Size"),
    ("Esc", "Close Modal / Cancel Draft"),
];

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

fn render_canvas_section(ui: &mut egui::Ui, draft: &mut SettingsDraft, just_opened: bool) {
    ui.label(mono("CANVAS & DEFAULTS", 11.0, theme::SPARK).strong());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let label = ui.label("Default width (px):");
        let field = ui
            .add(egui::TextEdit::singleline(&mut draft.width_text).desired_width(90.0))
            .labelled_by(label.id);
        if just_opened {
            field.request_focus();
        }
    });
    ui.horizontal(|ui| {
        let label = ui.label("Default height (px):");
        ui.add(egui::TextEdit::singleline(&mut draft.height_text).desired_width(90.0))
            .labelled_by(label.id);
    });
    ui.horizontal(|ui| {
        let label = ui.label("Default background:");
        let field = ui
            .add(egui::TextEdit::singleline(&mut draft.background_hex_text).desired_width(90.0))
            .labelled_by(label.id);
        if field.changed()
            && let Some(parsed) = parse_hex_rgb(&draft.background_hex_text)
        {
            draft.background_color = parsed;
        }
        let (swatch, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
        ui.painter().rect(
            swatch,
            theme::RADIUS_FRAME,
            to_color32(draft.background_color),
            theme::hairline_stroke(),
            egui::StrokeKind::Inside,
        );
    });
    ui.horizontal(|ui| {
        for (name, color) in BG_PRESETS {
            if forge_secondary_button(ui, name).clicked() {
                draft.background_color = color;
                draft.background_hex_text = format_hex_rgb(color);
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let label = ui.label("Default brush size (px):");
        ui.add(egui::TextEdit::singleline(&mut draft.brush_size_text).desired_width(90.0))
            .labelled_by(label.id);
    });
    ui.checkbox(&mut draft.pixel_grid_default, "Show pixel grid by default");
    ui.horizontal(|ui| {
        let label = ui.label("Pixel grid min zoom (x):");
        ui.add(egui::TextEdit::singleline(&mut draft.pixel_grid_min_zoom_text).desired_width(90.0))
            .labelled_by(label.id);
        ui.label(mono("(2.0..=16.0)", 10.5, theme::TEXT_SECONDARY));
    });
}

fn render_history_section(
    ui: &mut egui::Ui,
    draft: &mut SettingsDraft,
    undo_len: usize,
    redo_len: usize,
    max_snapshots: usize,
) {
    ui.label(mono("HISTORY", 11.0, theme::SPARK).strong());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let label = ui.label("Max undo/redo snapshots:");
        ui.add(egui::TextEdit::singleline(&mut draft.history_limit_text).desired_width(90.0))
            .labelled_by(label.id);
        ui.label(mono("(1..=512)", 10.5, theme::TEXT_SECONDARY));
    });
    ui.add_space(4.0);
    ui.label(mono(
        format!("Current session: Undo {undo_len}/{max_snapshots} · Redo {redo_len}"),
        11.0,
        theme::TEXT_SECONDARY,
    ));
    ui.label(
        egui::RichText::new("Lowering the limit trims only the oldest snapshots immediately.")
            .color(theme::TEXT_SECONDARY)
            .size(11.0),
    );
}

fn render_interface_section(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    ui.label(mono("INTERFACE", 11.0, theme::SPARK).strong());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label("Chrome density:");
        ui.radio_value(
            &mut draft.chrome_density,
            ChromeDensity::Standard,
            "Standard",
        );
        ui.radio_value(&mut draft.chrome_density, ChromeDensity::Compact, "Compact");
    });
    ui.checkbox(
        &mut draft.show_shortcut_hints,
        "Show keyboard shortcut hints on tool tiles",
    );
    ui.add_space(6.0);
    ui.label(mono("KEYBOARD SHORTCUTS", 11.0, theme::SPARK).strong());
    ui.add_space(2.0);
    egui::Grid::new("settings_shortcuts_grid")
        .num_columns(2)
        .spacing([12.0, 3.0])
        .show(ui, |ui| {
            for (keys, desc) in SHORTCUT_REFERENCE {
                ui.label(mono(keys, 10.5, theme::STEEL));
                ui.label(mono(desc, 10.5, theme::TEXT_SECONDARY));
                ui.end_row();
            }
        });
}

#[cfg_attr(
    target_arch = "wasm32",
    expect(
        clippy::needless_pass_by_ref_mut,
        reason = "desktop target mutates draft.telemetry_opt_in; wasm32 disables outbound telemetry"
    )
)]
fn render_privacy_section(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    ui.label(mono("PRIVACY & TELEMETRY", 11.0, theme::SPARK).strong());
    ui.add_space(4.0);
    #[cfg(not(target_arch = "wasm32"))]
    {
        ui.checkbox(
            &mut draft.telemetry_opt_in,
            "Opt in to content-free remote telemetry (takes effect on restart)",
        );
        let env_override =
            crate::telemetry::Config::env_consent_override_from(|k| std::env::var(k).ok());
        if let Some(enabled) = env_override {
            let status = if enabled {
                "Environment override active: CRUST_TELEMETRY=1 (enabled)"
            } else {
                "Environment override active: CRUST_TELEMETRY=0 (disabled)"
            };
            ui.label(mono(status, 11.0, theme::STATUS_WAITING));
        }
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(
                "Telemetry is off by default and requires explicit opt-in plus configured \
                 collector credentials. Crust never sends pixels, filenames, or local paths \
                 (see PRIVACY.md).",
            )
            .color(theme::TEXT_SECONDARY)
            .size(11.0),
        );
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = draft;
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
            .color(theme::TEXT_SECONDARY)
            .size(11.0),
        );
    }
}

impl PaintApp {
    /// Renders the body of the `Settings...` modal dialog.
    /// Returns `true` when an interactive control inside the body handled the frame's click.
    pub(super) fn ui_settings_modal_body(&mut self, ui: &mut egui::Ui, just_opened: bool) -> bool {
        let undo_len = self.state.history.undo_len();
        let redo_len = self.state.history.redo_len();
        let max_snapshots = self.state.history.max_snapshots();
        let mut selected_section = None;
        let mut body_acted = false;

        if let ActiveModal::Settings(draft) = &mut self.state.modal {
            ui.set_min_width(430.0);
            ui.horizontal(|ui| {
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

            match draft.section {
                SettingsSection::Canvas => render_canvas_section(ui, draft, just_opened),
                SettingsSection::History => {
                    render_history_section(ui, draft, undo_len, redo_len, max_snapshots);
                }
                SettingsSection::Interface => render_interface_section(ui, draft),
                SettingsSection::Privacy => render_privacy_section(ui, draft),
            }

            if let Some(msg) = &draft.error {
                ui.add_space(6.0);
                ui.colored_label(theme::STATUS_ERROR, msg.as_str());
            }
            ui.add_space(8.0);
        }

        if let Some(section) = selected_section {
            self.state.set_settings_section(section);
        }
        body_acted
    }
}
