//! Help menu and `About Crust` / `Check for Updates...` modal rendering for [`PaintApp`].

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::TryRecvError;

use eframe::egui;

use super::{PaintApp, forge_secondary_button};
use crate::theme;
use crate::updates::{self, AppMetadata, UpdateCheckState};

fn mono_label(text: impl Into<String>, size: f32, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text)
        .font(egui::FontId::monospace(size))
        .color(color)
}

impl PaintApp {
    /// Renders the top-level `Help` menu (`About Crust`, `Check for Updates...`, `Wiki`).
    pub(super) fn ui_help_menu(&mut self, ui: &mut egui::Ui) {
        Self::menu_button(ui, "Help", |ui| {
            if ui.button("About Crust").clicked() {
                self.state.open_about_modal();
                ui.close();
            }
            if ui.button("Check for Updates...").clicked() {
                let ctx = ui.ctx().clone();
                self.trigger_update_check(&ctx);
                ui.close();
            }
            ui.separator();
            if ui.button("Wiki / Documentation").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(updates::WIKI_URL));
                ui.close();
            }
        });
    }

    /// Starts an explicit on-demand update check without background polling or `wasm32` fetches.
    pub(super) fn trigger_update_check(&mut self, ctx: &egui::Context) {
        self.state.open_check_updates_modal();
        #[cfg(not(target_arch = "wasm32"))]
        if self.update_rx.is_none() {
            self.state.update_check = UpdateCheckState::Checking;
            self.update_rx = Some(updates::spawn_update_check(ctx.clone()));
        }
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
    }

    /// Polls any in-flight desktop update check result without blocking the UI thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn pump_update_check(&mut self) {
        let Some(rx) = &self.update_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(outcome) => {
                self.state.update_check = outcome;
                self.update_rx = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.state.update_check =
                    UpdateCheckState::Error("Update check worker exited unexpectedly.".to_owned());
                self.update_rx = None;
            }
        }
    }

    /// Renders the body of the `About Crust` modal.
    pub(super) fn ui_about_modal_body(ui: &mut egui::Ui) {
        let meta = AppMetadata::current();
        ui.label(mono_label(
            format!("Crust v{}", meta.version),
            15.0,
            theme::SPARK,
        ));
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Fast, minimal pixel-art Paint application in Rust.")
                .color(theme::TEXT_SECONDARY),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(mono_label("Target:", 12.0, theme::TEXT_SECONDARY));
            ui.label(mono_label(&meta.target, 12.0, theme::TEXT));
        });
        ui.horizontal(|ui| {
            ui.label(mono_label("License:", 12.0, theme::TEXT_SECONDARY));
            ui.label(mono_label(meta.license, 12.0, theme::TEXT));
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if forge_secondary_button(ui, "Wiki").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(meta.wiki_url));
            }
            if forge_secondary_button(ui, "Releases").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(meta.releases_url));
            }
            if forge_secondary_button(ui, "Repository").clicked() {
                ui.ctx()
                    .open_url(egui::OpenUrl::new_tab(meta.repository_url));
            }
        });
        ui.add_space(6.0);
    }

    /// Renders the body of the `Check for Updates` modal.
    pub(super) fn ui_check_updates_modal_body(&mut self, ui: &mut egui::Ui) {
        match self.state.update_check.clone() {
            UpdateCheckState::Idle => {
                ui.label("Click Check for Updates... to query the latest release.");
            }
            UpdateCheckState::Checking => {
                ui.label(mono_label(
                    "Checking GitHub Releases for updates...",
                    13.0,
                    theme::STATUS_WAITING,
                ));
                ui.label(
                    egui::RichText::new("You can close this window at any time while checking.")
                        .color(theme::TEXT_SECONDARY),
                );
            }
            UpdateCheckState::UpToDate {
                current,
                latest,
                release_url,
            } => {
                ui.label(mono_label(
                    format!("Crust v{current} is up to date (latest: v{latest})."),
                    13.0,
                    theme::STATUS_LIVE,
                ));
                ui.add_space(6.0);
                if forge_secondary_button(ui, "Open Releases").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(release_url));
                }
            }
            UpdateCheckState::UpdateAvailable {
                current,
                latest,
                release_name,
                release_url,
                notes_excerpt,
            } => {
                Self::ui_update_available_body(
                    ui,
                    &current,
                    &latest,
                    &release_name,
                    &release_url,
                    notes_excerpt.as_deref(),
                );
            }
            UpdateCheckState::Error(err) => {
                ui.colored_label(theme::STATUS_ERROR, err);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if forge_secondary_button(ui, "Retry").clicked() {
                        let ctx = ui.ctx().clone();
                        self.trigger_update_check(&ctx);
                    }
                    if forge_secondary_button(ui, "Open Releases").clicked() {
                        ui.ctx()
                            .open_url(egui::OpenUrl::new_tab(updates::RELEASES_URL));
                    }
                });
            }
            UpdateCheckState::WebManaged {
                current,
                releases_url,
            } => {
                Self::ui_web_managed_body(ui, &current, &releases_url);
            }
        }
        ui.add_space(6.0);
    }

    fn ui_update_available_body(
        ui: &mut egui::Ui,
        current: &str,
        latest: &str,
        release_name: &str,
        release_url: &str,
        notes_excerpt: Option<&str>,
    ) {
        ui.label(mono_label(
            format!("Update available: v{latest} (installed: v{current})"),
            13.0,
            theme::SPARK,
        ));
        ui.label(
            egui::RichText::new(format!("Release: {release_name}")).color(theme::TEXT_SECONDARY),
        );
        if let Some(notes) = notes_excerpt {
            ui.add_space(6.0);
            ui.label(mono_label(notes, 11.5, theme::TEXT));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if forge_secondary_button(ui, "Open Releases").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(release_url));
            }
            if forge_secondary_button(ui, "Open Wiki").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(updates::WIKI_URL));
            }
        });
    }

    fn ui_web_managed_body(ui: &mut egui::Ui, current: &str, releases_url: &str) {
        ui.label(mono_label(
            format!("Crust Web v{current} updates automatically on reload."),
            13.0,
            theme::STATUS_LIVE,
        ));
        ui.label(
            egui::RichText::new(
                "Browser builds preserve zero-network CSP and make no outbound API calls.",
            )
            .color(theme::TEXT_SECONDARY),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if forge_secondary_button(ui, "Open Releases").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(releases_url));
            }
            if forge_secondary_button(ui, "Open Wiki").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(updates::WIKI_URL));
            }
        });
    }
}
