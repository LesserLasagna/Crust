//! Help menu and `About Crust` / `Check for Updates...` modal rendering for [`PaintApp`].

use eframe::egui;

use super::chrome::{menu_item_with_hint, mono, quiet_menu_button};
use super::{PaintApp, forge_secondary_button};
use crate::theme;
use crate::updates::{self, AppMetadata, UpdateCheckState};

impl PaintApp {
    /// Renders the top-level `Help` menu (`About Crust`, `Check for Updates...`, `Auto-Update`, `Wiki`).
    pub(super) fn ui_help_menu(&mut self, ui: &mut egui::Ui) {
        quiet_menu_button(ui, "Help", |ui| {
            if menu_item_with_hint(ui, "About Crust", "", true, None).clicked() {
                self.state.open_about_modal();
                ui.close();
            }
            if menu_item_with_hint(ui, "Check for Updates...", "", true, None).clicked() {
                let ctx = ui.ctx().clone();
                self.trigger_update_check(&ctx);
                ui.close();
            }
            let auto_update = self.state.preferences.auto_update;
            if menu_item_with_hint(ui, "Auto-Update", "", true, Some(auto_update)).clicked() {
                self.state.set_auto_update(!auto_update);
            }
            ui.separator();
            if menu_item_with_hint(ui, "Wiki / Documentation", "", true, None).clicked() {
                let _ = updates::open_external_url(ui.ctx(), updates::WIKI_URL);
                ui.close();
            }
        });
    }

    const fn is_update_check_in_flight(&self) -> bool {
        self.update_rx.is_some()
    }

    /// Runs the platform startup update check: desktop checks GitHub Releases
    /// only when `auto_update` is opted in; `wasm32` checks same-origin `/version.json`.
    pub(super) fn start_startup_update_check(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.state.preferences.auto_update {
            self.spawn_background_update_check(ctx);
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.spawn_background_update_check(ctx);
            self.record_web_focus_update_check(ctx);
        }
    }

    /// Spawns a non-blocking update check without opening the modal (used at startup when `Auto-Update` is enabled).
    pub(super) fn spawn_background_update_check(&mut self, ctx: &egui::Context) {
        if self.update_rx.is_some() {
            return;
        }
        self.pending_update_notify = true;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.update_rx = Some(updates::spawn_update_check(ctx.clone()));
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.update_rx = Some(crate::web::spawn_web_version_check(ctx.clone()));
        }
    }

    /// Starts an explicit on-demand update check (GitHub Releases on desktop, same-origin `/version.json` on `wasm32`).
    pub(super) fn trigger_update_check(&mut self, ctx: &egui::Context) {
        self.state.update_popup = None;
        self.state.open_check_updates_modal();
        self.spawn_background_update_check(ctx);
        self.pending_update_notify = false;
    }

    /// Polls any in-flight update check and desktop self-update installation without blocking UI rendering.
    pub(super) fn pump_update_check(&mut self) {
        if let Some(rx) = &self.update_rx {
            match rx.try_recv() {
                Ok(outcome) => {
                    let found_update = matches!(outcome, UpdateCheckState::UpdateAvailable { .. });
                    self.update_rx = None;
                    self.state.update_check = outcome;
                    if found_update && self.pending_update_notify {
                        let drag_active = self.state.drag.is_some()
                            || self.state.resize_drag.is_some()
                            || self.state.selection_resize_drag.is_some();
                        if !drag_active {
                            self.pending_update_notify = false;
                            let _ = self.state.show_update_popup_from_check();
                        }
                    } else {
                        self.pending_update_notify = false;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        self.state.update_check = UpdateCheckState::Error(
                            "Update check worker exited unexpectedly.".to_owned(),
                        );
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        self.state.update_check = UpdateCheckState::WebManaged;
                    }
                    self.pending_update_notify = false;
                    self.update_rx = None;
                }
            }
        }
        if self.update_rx.is_none() && self.pending_update_notify {
            let drag_active = self.state.drag.is_some()
                || self.state.resize_drag.is_some()
                || self.state.selection_resize_drag.is_some();
            if !drag_active {
                self.pending_update_notify = false;
                if matches!(
                    self.state.update_check,
                    UpdateCheckState::UpdateAvailable { .. }
                ) {
                    let _ = self.state.show_update_popup_from_check();
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(rx) = &self.self_update_rx {
            match rx.try_recv() {
                Ok(outcome) => {
                    self.self_update_status = Some(outcome);
                    self.self_update_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.self_update_status =
                        Some(Err("Self-update worker exited unexpectedly.".to_owned()));
                    self.self_update_rx = None;
                }
            }
        }
    }

    /// Renders the body of the `About Crust` modal. Returns `true` if a link button was clicked.
    pub(super) fn ui_about_modal_body(ui: &mut egui::Ui) -> bool {
        let palette = theme::active_palette(ui.ctx());
        let meta = AppMetadata::current();
        let mut acted = false;
        ui.label(mono(
            ui.ctx(),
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
            ui.label(mono(ui.ctx(), "Target:", 12.0, palette.text_secondary));
            ui.label(mono(ui.ctx(), &meta.target, 12.0, palette.text));
        });
        ui.horizontal(|ui| {
            ui.label(mono(ui.ctx(), "License:", 12.0, palette.text_secondary));
            ui.label(mono(ui.ctx(), meta.license, 12.0, palette.text));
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
    /// button (such as `Retry`, `Check Now`, `Update Now`, `Reload to Update`, or a link) handled
    /// this frame's activation.
    pub(super) fn ui_check_updates_modal_body(&mut self, ui: &mut egui::Ui) -> bool {
        let palette = theme::active_palette(ui.ctx());
        let mut acted = false;
        if self.is_update_check_in_flight() {
            ui.label(mono(
                ui.ctx(),
                "Checking for updates...",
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
                    ui.ctx(),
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
                tag_name,
                release_name,
                release_url,
                notes_excerpt,
            } => {
                acted = self.ui_update_available_body(
                    ui,
                    &current,
                    &latest,
                    &tag_name,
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

    #[expect(
        clippy::too_many_arguments,
        reason = "renders all fields of UpdateCheckState::UpdateAvailable"
    )]
    fn ui_update_available_body(
        &mut self,
        ui: &mut egui::Ui,
        current: &str,
        latest: &str,
        #[cfg_attr(
            target_arch = "wasm32",
            expect(
                unused_variables,
                reason = "tag_name is only used by desktop self-update"
            )
        )]
        tag_name: &str,
        release_name: &str,
        release_url: &str,
        notes_excerpt: Option<&str>,
    ) -> bool {
        let palette = theme::active_palette(ui.ctx());
        let mut acted = false;
        ui.label(mono(
            ui.ctx(),
            format!("Update available: v{latest} (installed: v{current})"),
            13.0,
            palette.spark,
        ));
        ui.label(
            egui::RichText::new(format!("Release: {release_name}")).color(palette.text_secondary),
        );
        if let Some(notes) = notes_excerpt {
            ui.add_space(6.0);
            ui.label(mono(ui.ctx(), notes, 11.5, palette.text));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.self_update_rx.is_some() {
            ui.add_space(6.0);
            ui.label(mono(
                ui.ctx(),
                "Downloading & verifying SHA-256...",
                12.0,
                palette.status_waiting,
            ));
        } else if let Some(status) = self.self_update_status.clone() {
            ui.add_space(6.0);
            match status {
                Ok(installed) => {
                    ui.label(mono(
                        ui.ctx(),
                        format!("Verified update {} installed.", installed.tag),
                        12.0,
                        palette.status_live,
                    ));
                }
                Err(err) => {
                    ui.colored_label(palette.status_error, err);
                }
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let installed_exe = self
                    .self_update_status
                    .as_ref()
                    .and_then(|res| res.as_ref().ok())
                    .map(|installed| installed.exe_path.clone());
                if let Some(exe_path) = installed_exe {
                    if forge_secondary_button(ui, "Restart Now").clicked() {
                        acted = true;
                        self.state.request_update_restart(exe_path);
                    }
                } else if self.self_update_rx.is_none()
                    && forge_secondary_button(ui, "Update Now").clicked()
                {
                    acted = true;
                    self.self_update_status = None;
                    self.self_update_rx = Some(updates::spawn_self_update(
                        ui.ctx().clone(),
                        tag_name.to_owned(),
                    ));
                }
            }
            #[cfg(target_arch = "wasm32")]
            if forge_secondary_button(ui, "Reload to Update").clicked() {
                acted = true;
                self.state.request_update_reload();
            }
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
            ui.ctx(),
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
