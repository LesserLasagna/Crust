//! Non-blocking top-right update notification popup and `wasm32` focus-return cooldown.

use eframe::egui;

use super::chrome::mono;
use super::{PaintApp, forge_primary_button, forge_secondary_button};
use crate::state::ActiveModal;
use crate::theme;
use crate::updates::{self, UpdateCheckState};

/// Minimum cooldown (seconds) between `wasm32` focus-return `/version.json` checks.
#[cfg_attr(
    all(not(target_arch = "wasm32"), not(test)),
    expect(dead_code, reason = "used by wasm32 focus-return check and unit tests")
)]
pub(super) const WEB_FOCUS_UPDATE_COOLDOWN_SECS: f64 = 300.0;

/// Per-instance popup surface and `wasm32` focus-return check bookkeeping.
#[derive(Debug)]
#[cfg_attr(not(target_arch = "wasm32"), derive(Default))]
pub(super) struct UpdatePopupState {
    web_mode: bool,
    #[cfg(target_arch = "wasm32")]
    last_web_check_secs: Option<f64>,
    #[cfg(target_arch = "wasm32")]
    web_was_focused: bool,
}

#[cfg(target_arch = "wasm32")]
impl Default for UpdatePopupState {
    fn default() -> Self {
        Self {
            web_mode: true,
            last_web_check_secs: None,
            web_was_focused: true,
        }
    }
}

/// Returns `true` when browser focus has just returned, no check is already in
/// flight, and at least [`WEB_FOCUS_UPDATE_COOLDOWN_SECS`] seconds elapsed since
/// the last check.
#[must_use]
#[cfg_attr(
    all(not(target_arch = "wasm32"), not(test)),
    expect(dead_code, reason = "used by wasm32 focus-return check and unit tests")
)]
pub(super) fn should_spawn_web_focus_update_check(
    prev_focused: bool,
    now_focused: bool,
    now_secs: f64,
    last_check_secs: Option<f64>,
    in_flight: bool,
) -> bool {
    if !now_focused || prev_focused || in_flight || !now_secs.is_finite() {
        return false;
    }
    last_check_secs
        .is_none_or(|last| !last.is_finite() || (now_secs - last) >= WEB_FOCUS_UPDATE_COOLDOWN_SECS)
}

/// Formats a release version string with a single leading `v` (never `vv`).
#[must_use]
pub(super) fn format_version_tag(raw: &str) -> String {
    let stripped = raw.trim().trim_start_matches(['v', 'V']);
    format!("v{stripped}")
}

enum PopupAction {
    None,
    Reload,
    OpenRelease(String),
    Skip,
    Dismiss,
}

impl PaintApp {
    /// Records an unsuppressed `UpdateAvailable` notification for the non-blocking
    /// popup, returning `true` when the popup is shown.
    pub fn notify_update_available(
        &mut self,
        current: &str,
        latest: &str,
        release_name: &str,
        release_url: &str,
    ) -> bool {
        self.state.update_check = UpdateCheckState::UpdateAvailable {
            current: current.to_owned(),
            latest: latest.to_owned(),
            tag_name: format_version_tag(latest),
            release_name: release_name.to_owned(),
            release_url: release_url.to_owned(),
            notes_excerpt: None,
        };
        self.state.show_update_popup_from_check()
    }

    /// Configures whether the non-blocking update popup renders the browser
    /// (`Reload to Update`) or desktop (`View Release`) primary action.
    pub const fn set_update_popup_web_mode(&mut self, web_mode: bool) {
        self.update_popup_state.web_mode = web_mode;
    }

    /// Returns whether a non-blocking update popup notification is active.
    #[must_use]
    pub const fn has_update_popup(&self) -> bool {
        self.state.update_popup.is_some()
    }

    /// Returns the persistently skipped release version, if any.
    #[must_use]
    pub fn skipped_update_version(&self) -> Option<&str> {
        self.state.preferences.skipped_update_version.as_deref()
    }

    /// Records the timestamp and initial focus state after a `wasm32` startup check.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn record_web_focus_update_check(&mut self, ctx: &egui::Context) {
        let (now_secs, focused) = ctx.input(|i| (i.time, i.focused));
        self.update_popup_state.last_web_check_secs = Some(now_secs);
        self.update_popup_state.web_was_focused = focused;
    }

    /// Spawns a same-origin `/version.json` check on `wasm32` when browser focus
    /// returns after the [`WEB_FOCUS_UPDATE_COOLDOWN_SECS`] cooldown.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn maybe_spawn_web_focus_update_check(&mut self, ctx: &egui::Context) {
        let (now_secs, now_focused) = ctx.input(|i| (i.time, i.focused));
        let should_check = should_spawn_web_focus_update_check(
            self.update_popup_state.web_was_focused,
            now_focused,
            now_secs,
            self.update_popup_state.last_web_check_secs,
            self.update_rx.is_some(),
        );
        self.update_popup_state.web_was_focused = now_focused;
        if should_check {
            self.update_popup_state.last_web_check_secs = Some(now_secs);
            self.spawn_background_update_check(ctx);
        }
    }

    /// Renders the non-blocking update notification popup anchored top-right inside
    /// `viewport_bounds`. Hidden while any modal is open without discarding state.
    pub(super) fn ui_update_popup(&mut self, ctx: &egui::Context, viewport_bounds: egui::Rect) {
        if self.state.modal != ActiveModal::None {
            return;
        }
        let Some(notif) = self.state.update_popup.clone() else {
            return;
        };

        let palette = theme::active_palette(ctx);
        let content = ctx.content_rect();
        let right_inset = (content.right() - viewport_bounds.right()).max(0.0) + 10.0;
        let top_inset = (viewport_bounds.top() - content.top()).max(0.0) + 10.0;
        let max_width = (viewport_bounds.width() - 20.0).clamp(180.0, 320.0);
        let max_height = (viewport_bounds.height() - 20.0).max(80.0);
        let web_mode = self.update_popup_state.web_mode;
        let mut action = PopupAction::None;

        let area_resp = egui::Area::new(egui::Id::unique("crust_update_popup"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-right_inset, top_inset))
            .show(ctx, |ui| {
                palette.modal_frame().show(ui, |ui| {
                    ui.set_max_width(max_width);
                    egui::ScrollArea::vertical()
                        .id_salt("crust_update_popup_scroll")
                        .max_height(max_height)
                        .auto_shrink([true, true])
                        .animated(false)
                        .show(ui, |ui| {
                            ui.label(mono(ctx, "UPDATE AVAILABLE", 11.0, palette.spark).strong());
                            ui.add_space(2.0);
                            let latest_tag = format_version_tag(&notif.latest);
                            let current_tag = format_version_tag(&notif.current);
                            ui.label(mono(
                                ctx,
                                format!("{latest_tag} (installed: {current_tag})"),
                                12.0,
                                palette.text,
                            ));
                            let trimmed_name = notif.release_name.trim();
                            if !trimmed_name.is_empty()
                                && trimmed_name != notif.latest.trim()
                                && trimmed_name != latest_tag
                            {
                                ui.label(
                                    egui::RichText::new(trimmed_name)
                                        .font(theme::proportional_font_id(ctx, 11.0))
                                        .color(palette.text_secondary),
                                );
                            }
                            if let Some(notes) = notif.notes_excerpt.as_deref() {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(notes)
                                        .font(theme::proportional_font_id(ctx, 11.0))
                                        .color(palette.text_secondary),
                                );
                            }
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                if web_mode {
                                    if forge_primary_button(ui, "Reload to Update").clicked() {
                                        action = PopupAction::Reload;
                                    }
                                    if forge_secondary_button(ui, "Releases").clicked() {
                                        action =
                                            PopupAction::OpenRelease(notif.release_url.clone());
                                    }
                                } else if forge_primary_button(ui, "View Release").clicked() {
                                    action = PopupAction::OpenRelease(notif.release_url.clone());
                                }
                                if forge_secondary_button(ui, "Skip this version").clicked() {
                                    action = PopupAction::Skip;
                                }
                                if forge_secondary_button(ui, "Dismiss").clicked() {
                                    action = PopupAction::Dismiss;
                                }
                            });
                        });
                });
            });

        theme::paint_window_brackets(ctx, &area_resp.response, true, palette);

        match action {
            PopupAction::None => {}
            PopupAction::Reload => {
                self.state.update_popup = None;
                self.state.request_update_reload();
            }
            PopupAction::OpenRelease(url) => {
                let _ = updates::open_external_url(ctx, &url);
            }
            PopupAction::Skip => self.state.skip_update_popup_version(),
            PopupAction::Dismiss => self.state.dismiss_update_popup(),
        }
    }
}
