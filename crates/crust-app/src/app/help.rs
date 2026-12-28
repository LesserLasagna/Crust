//! Help menu and `About Crust` / `Check for Updates...` modal rendering for [`PaintApp`].

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::TryRecvError;

use eframe::egui;

use super::chrome::{menu_item_with_hint, mono, quiet_menu_button};
use super::{PaintApp, forge_secondary_button};
use crate::theme;
use crate::updates::{self, AppMetadata, UpdateCheckState};

impl PaintApp {
    /// Renders the top-level `Help` menu (`About Crust`, `Check for Updates...`, `Wiki`).
    pub(super) fn ui_help_menu(&mut self, ui: &mut egui::Ui) {
        quiet_menu_button(ui, "Help", |ui| {
            if menu_item_with_hint(ui, "About Crust", "", true, None, "About Crust").clicked() {
                self.state.open_about_modal();
                ui.close();
            }
            if menu_item_with_hint(
                ui,
                "Check for Updates...",
                "",
                true,
                None,
                "Check for Updates...",
            )
            .clicked()
            {
                let ctx = ui.ctx().clone();
                self.trigger_update_check(&ctx);
                ui.close();
            }
            ui.separator();
            if menu_item_with_hint(
                ui,
                "Wiki / Documentation",
                "",
                true,
                None,
                "Wiki / Documentation",
            )
            .clicked()
            {
                let _ = updates::open_external_url(ui.ctx(), updates::WIKI_URL);
                ui.close();
            }
        });
    }

    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            clippy::unused_self,
            reason = "desktop target inspects self.update_rx for in-flight state"
        )
    )]
    const fn is_update_check_in_flight(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.update_rx.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    /// Starts an explicit on-demand update check without background polling or `wasm32` fetches.
    pub(super) fn trigger_update_check(&mut self, ctx: &egui::Context) {
        self.state.open_check_updates_modal();
        #[cfg(not(target_arch = "wasm32"))]
        if self.update_rx.is_none() {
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

    /// Renders the body of the `About Crust` modal. Returns `true` if a link button was clicked.
    pub(super) fn ui_about_modal_body(ui: &mut egui::Ui) -> bool {
        let palette = theme::active_palette(ui.ctx());
        let meta = AppMetadata::current();
        let mut acted = false;
        ui.label(mono(
            format!("Crust v{}", meta.version),
            15.0,
            palette.spark,
        ));
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Fast, minimal pixel-art Paint application in Rust.")
                .color(palette.text_secondary),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(mono("Target:", 12.0, palette.text_secondary));
            ui.label(mono(&meta.target, 12.0, palette.text));
        });
        ui.horizontal(|ui| {
            ui.label(mono("License:", 12.0, palette.text_secondary));
            ui.label(mono(meta.license, 12.0, palette.text));
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if forge_secondary_button(ui, "Wiki").clicked() {
                acted = true;
                let _ = updates::open_external_url(ui.ctx(), meta.wiki_url);
            }
            if forge_secondary_button(ui, "Releases").clicked() {
                acted = true;
                let _ = updates::open_external_url(ui.ctx(), meta.releases_url);
            }
            if forge_secondary_button(ui, "Repository").clicked() {
                acted = true;
                let _ = updates::open_external_url(ui.ctx(), meta.repository_url);
            }
        });
        ui.add_space(6.0);
        acted
    }

    /// Renders the body of the `Check for Updates` modal. Returns `true` if an interactive
    /// button (such as `Retry`, `Check Now`, or a link) handled this frame's activation.
    pub(super) fn ui_check_updates_modal_body(&mut self, ui: &mut egui::Ui) -> bool {
        let palette = theme::active_palette(ui.ctx());
        let mut acted = false;
        if self.is_update_check_in_flight() {
            ui.label(mono(
                "Checking GitHub Releases for updates...",
                13.0,
                palette.status_waiting,
            ));
            ui.label(
                egui::RichText::new("You can close this window at any time while checking.")
                    .color(palette.text_secondary),
            );
            ui.add_space(6.0);
            return false;
        }

        match self.state.update_check.clone() {
            UpdateCheckState::Idle => {
                ui.label("No update check run yet in this session.");
                ui.add_space(6.0);
                if forge_secondary_button(ui, "Check Now").clicked() {
                    acted = true;
                    let ctx = ui.ctx().clone();
                    self.trigger_update_check(&ctx);
                }
            }
            UpdateCheckState::UpToDate {
                current,
                latest,
                release_url,
            } => {
                ui.label(mono(
                    format!("Crust v{current} is up to date (latest: v{latest})."),
                    13.0,
                    palette.status_live,
                ));
                ui.add_space(6.0);
                if forge_secondary_button(ui, "Open Releases").clicked() {
                    acted = true;
                    let _ = updates::open_external_url(ui.ctx(), &release_url);
                }
            }
            UpdateCheckState::UpdateAvailable {
                current,
                latest,
                release_name,
                release_url,
                notes_excerpt,
            } => {
                acted = Self::ui_update_available_body(
                    ui,
                    &current,
                    &latest,
                    &release_name,
                    &release_url,
                    notes_excerpt.as_deref(),
                );
            }
            UpdateCheckState::Error(err) => {
                ui.colored_label(palette.status_error, err);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if forge_secondary_button(ui, "Retry").clicked() {
                        acted = true;
                        let ctx = ui.ctx().clone();
                        self.trigger_update_check(&ctx);
                    }
                    if forge_secondary_button(ui, "Open Releases").clicked() {
                        acted = true;
                        let _ = updates::open_external_url(ui.ctx(), updates::RELEASES_URL);
                    }
                });
            }
            UpdateCheckState::WebManaged => {
                acted = Self::ui_web_managed_body(ui);
            }
        }
        ui.add_space(6.0);
        acted
    }

    fn ui_update_available_body(
        ui: &mut egui::Ui,
        current: &str,
        latest: &str,
        release_name: &str,
        release_url: &str,
        notes_excerpt: Option<&str>,
    ) -> bool {
        let palette = theme::active_palette(ui.ctx());
        let mut acted = false;
        ui.label(mono(
            format!("Update available: v{latest} (installed: v{current})"),
            13.0,
            palette.spark,
        ));
        ui.label(
            egui::RichText::new(format!("Release: {release_name}")).color(palette.text_secondary),
        );
        if let Some(notes) = notes_excerpt {
            ui.add_space(6.0);
            ui.label(mono(notes, 11.5, palette.text));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if forge_secondary_button(ui, "Open Releases").clicked() {
                acted = true;
                let _ = updates::open_external_url(ui.ctx(), release_url);
            }
            if forge_secondary_button(ui, "Open Wiki").clicked() {
                acted = true;
                let _ = updates::open_external_url(ui.ctx(), updates::WIKI_URL);
            }
        });
        acted
    }

    fn ui_web_managed_body(ui: &mut egui::Ui) -> bool {
        let palette = theme::active_palette(ui.ctx());
        let meta = AppMetadata::current();
        let mut acted = false;
        ui.label(mono(
            format!(
                "Crust Web v{} updates automatically on reload.",
                meta.version
            ),
            13.0,
            palette.status_live,
        ));
        ui.label(
            egui::RichText::new(
                "Browser builds preserve zero-network CSP and make no outbound API calls.",
            )
            .color(palette.text_secondary),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if forge_secondary_button(ui, "Open Releases").clicked() {
                acted = true;
                let _ = updates::open_external_url(ui.ctx(), meta.releases_url);
            }
            if forge_secondary_button(ui, "Open Wiki").clicked() {
                acted = true;
                let _ = updates::open_external_url(ui.ctx(), meta.wiki_url);
            }
        });
        acted
    }
}
