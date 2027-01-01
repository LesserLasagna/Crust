//! Application Settings modal draft, validation, and preference application for [`PaintAppState`].

#[cfg(all(not(target_arch = "wasm32"), test))]
use std::path::PathBuf;

use crust_core::Canvas;

use super::resize::parse_bounded_dimensions;
use super::{ActiveModal, MAX_BRUSH_SIZE, MIN_BRUSH_SIZE, PaintAppState};
use crate::preferences::{
    AccessibilityConfig, ChromeDensity, MAX_HISTORY_LIMIT, MAX_PIXEL_GRID_ZOOM, MIN_HISTORY_LIMIT,
    MIN_PIXEL_GRID_ZOOM, UiTheme, UserPreferences, WorkspaceLayout, format_hex_rgb, parse_hex_rgb,
};

/// Active section tab inside the `Settings...` modal dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum SettingsSection {
    /// Default new-canvas dimensions, background color, brush size, and pixel grid options.
    #[default]
    Canvas,
    /// Bounded undo/redo stack capacity and live history stats.
    History,
    /// Chrome density, shortcut-hint visibility, and keyboard shortcuts overview.
    Interface,
    /// WCAG AAA themes, readable sans font, large targets, focus rings, and reduced flash.
    Accessibility,
    /// Opt-in remote telemetry preference and privacy policy summary.
    Privacy,
}

impl SettingsSection {
    /// All section tabs in display order.
    pub(crate) const ALL: [Self; 5] = [
        Self::Canvas,
        Self::History,
        Self::Interface,
        Self::Accessibility,
        Self::Privacy,
    ];

    /// Display label for this tab.
    #[must_use]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Canvas => "Canvas & Defaults",
            Self::History => "History",
            Self::Interface => "Interface",
            Self::Accessibility => "Accessibility",
            Self::Privacy => "Privacy & Telemetry",
        }
    }
}

/// Editable draft state held while `ActiveModal::Settings` is open.
#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "pixel grid, shortcut hints, edited telemetry consent, and initial consent snapshot are independent draft booleans"
)]
pub(crate) struct SettingsDraft {
    /// Currently selected settings section tab.
    pub(crate) section: SettingsSection,
    /// Editable default canvas width text.
    pub(crate) width_text: String,
    /// Editable default canvas height text.
    pub(crate) height_text: String,
    /// Single authoritative default background color text (`#RRGGBB`).
    pub(crate) background_hex_text: String,
    /// Editable default brush size text.
    pub(crate) brush_size_text: String,
    /// Whether the pixel grid starts enabled by default.
    pub(crate) pixel_grid_default: bool,
    /// Editable pixel-grid minimum zoom multiplier (e.g. `"4"` or `"4.04"`).
    pub(crate) pixel_grid_min_zoom_text: String,
    /// Editable undo/redo stack capacity text.
    pub(crate) history_limit_text: String,
    /// Whether the miniature history timeline strip is shown.
    pub(crate) show_history_timeline: bool,
    /// Whether undo, redo, and timeline jumps highlight the changed region.
    pub(crate) history_transition_effects: bool,
    /// Editable workspace chrome density mode.
    pub(crate) chrome_density: ChromeDensity,
    /// Whether shortcut badges appear on tool tiles.
    pub(crate) show_shortcut_hints: bool,
    /// Editable active UI theme (`DawnSignalis`, `NocturneForge`, `A11yDark`, or `A11yLight`).
    pub(crate) theme: UiTheme,
    /// Editable workspace panel layout (`ContextualSidebar` or `SlimRailTopStrip`).
    pub(crate) workspace_layout: WorkspaceLayout,
    /// Editable master WCAG AAA accessibility toggle.
    pub(crate) accessible_ui_mode: bool,
    /// Editable offline readable proportional sans font toggle (`>= 12.0` pt floor).
    pub(crate) readable_sans_font: bool,
    /// Editable `>= 28×28` pt interactive target toggle.
    pub(crate) large_targets: bool,
    /// Editable static `2.0`-pt outer focus ring & reduced flash toggle.
    pub(crate) strong_focus_and_reduced_flash: bool,
    /// Opt-in remote telemetry preference.
    pub(crate) telemetry_opt_in: bool,
    /// Snapshot of `telemetry_opt_in` when this draft opened, used to avoid
    /// overwriting a newer consent revocation from another desktop instance on
    /// unrelated edits.
    initial_telemetry_opt_in: bool,
    /// Opt-in automatic update notification preference shared with `Help -> Auto-Update`.
    pub(crate) auto_update: bool,
    /// Snapshot of `auto_update` when this draft opened, used to preserve
    /// concurrent changes from another instance on unrelated edits.
    initial_auto_update: bool,
    /// Inline validation error message shown inside the dialog, if any.
    pub(crate) error: Option<String>,
}

impl SettingsDraft {
    /// Constructs a draft initialized from `prefs` at the given section.
    #[must_use]
    pub(crate) fn from_preferences(prefs: &UserPreferences, section: SettingsSection) -> Self {
        Self {
            section,
            width_text: prefs.default_canvas_width.to_string(),
            height_text: prefs.default_canvas_height.to_string(),
            background_hex_text: format_hex_rgb(prefs.default_background_color),
            brush_size_text: prefs.default_brush_size.to_string(),
            pixel_grid_default: prefs.pixel_grid_default,
            pixel_grid_min_zoom_text: prefs.pixel_grid_min_zoom.to_string(),
            history_limit_text: prefs.history_limit.to_string(),
            show_history_timeline: prefs.show_history_timeline,
            history_transition_effects: prefs.history_transition_effects,
            chrome_density: prefs.chrome_density,
            show_shortcut_hints: prefs.show_shortcut_hints,
            theme: prefs.theme,
            workspace_layout: prefs.workspace_layout,
            accessible_ui_mode: prefs.accessible_ui_mode,
            readable_sans_font: prefs.readable_sans_font,
            large_targets: prefs.large_targets,
            strong_focus_and_reduced_flash: prefs.strong_focus_and_reduced_flash,
            telemetry_opt_in: prefs.telemetry_opt_in,
            initial_telemetry_opt_in: prefs.telemetry_opt_in,
            auto_update: prefs.auto_update,
            initial_auto_update: prefs.auto_update,
            error: None,
        }
    }

    /// Resolves effective runtime accessibility flags for live preview.
    #[must_use]
    pub(crate) const fn effective_accessibility(&self) -> AccessibilityConfig {
        AccessibilityConfig::from_flags(
            self.accessible_ui_mode,
            self.readable_sans_font,
            self.large_targets,
            self.strong_focus_and_reduced_flash,
        )
    }

    /// Toggles the master WCAG AAA accessibility switch, coupling the three granular
    /// flags and switching between standard and AAA theme polarity.
    pub(crate) const fn set_accessible_ui_mode(&mut self, enabled: bool) {
        self.accessible_ui_mode = enabled;
        self.readable_sans_font = enabled;
        self.large_targets = enabled;
        self.strong_focus_and_reduced_flash = enabled;
        if enabled {
            if !self.theme.is_a11y() {
                self.theme = UiTheme::A11yDark;
            }
        } else if self.theme.is_a11y() {
            self.theme = UiTheme::DawnSignalis;
        }
    }

    /// Updates `draft.theme` and clears `accessible_ui_mode` when switching to a non-AAA theme.
    pub(crate) const fn set_theme(&mut self, theme: UiTheme) {
        self.theme = theme;
        if !theme.is_a11y() {
            self.accessible_ui_mode = false;
        }
    }

    /// Validates all draft fields (including optional active renderer texture limits)
    /// and returns a sanitized [`UserPreferences`].
    pub(crate) fn validate(
        &self,
        max_texture_side: Option<u32>,
    ) -> Result<UserPreferences, String> {
        let (width, height) = parse_bounded_dimensions(&self.width_text, &self.height_text)?;
        if let Some(limit) = max_texture_side
            && (width > limit || height > limit)
        {
            return Err(format!(
                "Default canvas dimensions exceed this renderer's {limit} px texture limit"
            ));
        }
        if Canvas::validate_dimensions(width, height).is_err() {
            return Err(
                "Default canvas dimensions exceed the 64 MiB startup memory budget".to_owned(),
            );
        }

        let background_color = parse_hex_rgb(&self.background_hex_text)
            .ok_or_else(|| "Background color must be a valid #RRGGBB hex value".to_owned())?;

        let brush_size: u16 = self.brush_size_text.trim().parse().map_err(|_| {
            format!("Default brush size must be an integer ({MIN_BRUSH_SIZE}..={MAX_BRUSH_SIZE})")
        })?;
        if !(MIN_BRUSH_SIZE..=MAX_BRUSH_SIZE).contains(&brush_size) {
            return Err(format!(
                "Default brush size must be between {MIN_BRUSH_SIZE} and {MAX_BRUSH_SIZE}"
            ));
        }

        let pixel_grid_min_zoom: f32 =
            self.pixel_grid_min_zoom_text.trim().parse().map_err(|_| {
                format!(
                    "Pixel grid threshold must be a number ({MIN_PIXEL_GRID_ZOOM}..={MAX_PIXEL_GRID_ZOOM})"
                )
            })?;
        if !pixel_grid_min_zoom.is_finite()
            || !(MIN_PIXEL_GRID_ZOOM..=MAX_PIXEL_GRID_ZOOM).contains(&pixel_grid_min_zoom)
        {
            return Err(format!(
                "Pixel grid zoom threshold must be between {MIN_PIXEL_GRID_ZOOM:.1}x and {MAX_PIXEL_GRID_ZOOM:.1}x"
            ));
        }

        let history_limit: usize = self.history_limit_text.trim().parse().map_err(|_| {
            format!("History limit must be an integer ({MIN_HISTORY_LIMIT}..={MAX_HISTORY_LIMIT})")
        })?;
        if !(MIN_HISTORY_LIMIT..=MAX_HISTORY_LIMIT).contains(&history_limit) {
            return Err(format!(
                "History limit must be between {MIN_HISTORY_LIMIT} and {MAX_HISTORY_LIMIT}"
            ));
        }

        Ok(UserPreferences {
            default_canvas_width: width,
            default_canvas_height: height,
            default_background_color: background_color,
            default_brush_size: brush_size,
            pixel_grid_default: self.pixel_grid_default,
            pixel_grid_min_zoom,
            history_limit,
            show_history_timeline: self.show_history_timeline,
            history_transition_effects: self.history_transition_effects,
            chrome_density: self.chrome_density,
            show_shortcut_hints: self.show_shortcut_hints,
            theme: self.theme,
            workspace_layout: self.workspace_layout,
            accessible_ui_mode: self.accessible_ui_mode,
            readable_sans_font: self.readable_sans_font,
            large_targets: self.large_targets,
            strong_focus_and_reduced_flash: self.strong_focus_and_reduced_flash,
            telemetry_opt_in: self.telemetry_opt_in,
            auto_update: self.auto_update,
            skipped_update_version: None,
        }
        .sanitized())
    }
}

/// Where [`PaintAppState::confirm_settings`] persists updated preferences.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum PreferencesStorage {
    /// Keep preferences in memory only (default for headless tests).
    #[default]
    MemoryOnly,
    /// Persist to the platform default location (desktop file or `wasm32` `localStorage`).
    PlatformDefault,
    /// Persist to an explicit file path (used by persistence tests).
    #[cfg(all(not(target_arch = "wasm32"), test))]
    File(PathBuf),
}

impl PaintAppState {
    /// Creates a [`PaintAppState`] initialized from persisted [`UserPreferences`]
    /// backed by the platform default persistence store, bounding startup memory
    /// before allocating the initial canvas.
    #[must_use]
    pub(crate) fn with_preferences(prefs: UserPreferences) -> Self {
        let mut clean = prefs.sanitized();
        let (init_w, init_h, clamped_mem) =
            if Canvas::validate_dimensions(clean.default_canvas_width, clean.default_canvas_height)
                .is_err()
            {
                (
                    super::DEFAULT_CANVAS_WIDTH,
                    super::DEFAULT_CANVAS_HEIGHT,
                    true,
                )
            } else {
                (
                    clean.default_canvas_width,
                    clean.default_canvas_height,
                    false,
                )
            };
        if clamped_mem {
            clean.default_canvas_width = init_w;
            clean.default_canvas_height = init_h;
        }
        let mut state = Canvas::new(init_w, init_h, clean.default_background_color)
            .map_or_else(|_| Self::new(), Self::with_canvas);
        state.preferences_storage = PreferencesStorage::PlatformDefault;
        state.startup_canvas_pending_limit_check = true;
        state.apply_preferences(clean);
        if clamped_mem {
            state.status_message = format!(
                "Adjusted startup canvas to {init_w}x{init_h} (exceeded 64 MiB startup budget)"
            );
        }
        state
    }

    /// Overrides the preferences persistence backend (used by isolated unit tests).
    #[cfg(test)]
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            clippy::missing_const_for_fn,
            reason = "on wasm32 PreferencesStorage has no Drop-bearing variant so clippy suggests const; keep non-const for native File(PathBuf) parity"
        )
    )]
    pub(crate) fn set_preferences_storage(&mut self, storage: PreferencesStorage) {
        self.preferences_storage = storage;
    }

    /// Ensures the untouched preference-created startup canvas recovers cleanly
    /// if its dimensions exceed the active renderer's maximum texture side.
    /// Never overwrites later GUI or API documents.
    pub(crate) fn recover_initial_canvas_for_texture_limit(&mut self) {
        let Some(limit) = self.max_texture_side.filter(|&side| side >= 1) else {
            return;
        };
        if !self.startup_canvas_pending_limit_check {
            return;
        }
        self.startup_canvas_pending_limit_check = false;
        if self.document_generation != 0
            || self.canvas.is_dirty()
            || self.history.can_undo()
            || self.active_path.is_some()
        {
            return;
        }
        let cur_w = self.canvas.width();
        let cur_h = self.canvas.height();
        if cur_w <= limit && cur_h <= limit {
            return;
        }
        let next_w = cur_w.min(limit);
        let next_h = cur_h.min(limit);
        if let Ok(recovered) =
            Canvas::new(next_w, next_h, self.preferences.default_background_color)
        {
            self.canvas = recovered;
            self.preferences.default_canvas_width = next_w;
            self.preferences.default_canvas_height = next_h;
            self.texture_dirty = true;
            self.status_message = format!(
                "Adjusted startup canvas to {next_w}x{next_h} (renderer texture limit {limit} px)"
            );
        }
    }

    /// Applies `prefs` to live workspace state without mutating existing canvas pixels.
    pub(crate) fn apply_preferences(&mut self, prefs: UserPreferences) {
        let clean = prefs.sanitized();
        self.style.size = clean.default_brush_size;
        self.show_pixel_grid = clean.pixel_grid_default;
        self.history.set_max_snapshots(clean.history_limit);
        self.show_history_timeline = clean.show_history_timeline;
        self.preferences = clean;
        self.refresh_pixel_grid_notice();
    }

    /// Opens the `Settings...` modal dialog when no document modal is active,
    /// cancelling any active resize or stroke drag cleanly without disturbing
    /// open text drafts or floating selections.
    pub(crate) fn open_settings_modal(&mut self) {
        if self.modal != ActiveModal::None
            && !matches!(
                self.modal,
                ActiveModal::About | ActiveModal::CheckUpdates | ActiveModal::Settings(_)
            )
        {
            return;
        }
        self.cancel_drag_previews();
        let draft = SettingsDraft::from_preferences(&self.preferences, SettingsSection::Canvas);
        self.modal = ActiveModal::Settings(draft);
    }

    /// Switches the active section tab inside an open `Settings...` modal.
    pub(crate) const fn set_settings_section(&mut self, section: SettingsSection) {
        if let ActiveModal::Settings(draft) = &mut self.modal {
            draft.section = section;
        }
    }

    /// Resets the open `Settings...` modal draft to [`UserPreferences::default`]
    /// without closing or committing until the user clicks `Save`.
    pub(crate) fn reset_settings_draft_to_defaults(&mut self) {
        if let ActiveModal::Settings(draft) = &mut self.modal {
            let section = draft.section;
            let initial_consent = draft.initial_telemetry_opt_in;
            let initial_auto_update = draft.initial_auto_update;
            *draft = SettingsDraft::from_preferences(&UserPreferences::default(), section);
            draft.initial_telemetry_opt_in = initial_consent;
            draft.initial_auto_update = initial_auto_update;
        }
    }

    /// Validates, applies, and persists the open `Settings...` modal draft.
    /// Keeps the modal open with an inline error if validation fails.
    pub(crate) fn confirm_settings(&mut self) {
        let stored = (
            self.preferences.default_canvas_width.to_string(),
            self.preferences.default_canvas_height.to_string(),
        );
        let (mut validated, consent_changed, auto_update_changed) = match &mut self.modal {
            ActiveModal::Settings(draft) => {
                // Stored default dimensions the renderer cannot show must not block saving
                // unrelated settings; the texture limit applies once they are edited.
                let untouched = (draft.width_text.trim(), draft.height_text.trim())
                    == (stored.0.as_str(), stored.1.as_str());
                let max_side = self.max_texture_side.filter(|_| !untouched);
                match draft.validate(max_side) {
                    Ok(prefs) => {
                        let changed = draft.telemetry_opt_in != draft.initial_telemetry_opt_in;
                        let update_changed = draft.auto_update != draft.initial_auto_update;
                        (prefs, changed, update_changed)
                    }
                    Err(msg) => {
                        draft.error = Some(msg);
                        return;
                    }
                }
            }
            _ => return,
        };

        // Preserve latest persisted telemetry consent if another instance changed it
        // while this draft only modified unrelated settings. An opt-out of this instance
        // that failed to persist still wins; a failed opt-in is never replayed, so a
        // newer stored revocation cannot be overwritten.
        let persisted = self.latest_persisted_preferences();
        if !consent_changed
            && !self.telemetry_opt_out_unsaved
            && let Some(latest) = &persisted
        {
            validated.telemetry_opt_in = latest.telemetry_opt_in;
        }

        if !auto_update_changed && let Some(latest) = &persisted {
            validated.auto_update = latest.auto_update;
        }
        validated.skipped_update_version = persisted.as_ref().map_or_else(
            || self.preferences.skipped_update_version.clone(),
            |latest| latest.skipped_update_version.clone(),
        );
        self.apply_preferences(validated.clone());
        let save_result = self.persist_preferences(&validated);
        self.telemetry_opt_out_unsaved = save_result.is_err()
            && if consent_changed {
                !validated.telemetry_opt_in
            } else {
                self.telemetry_opt_out_unsaved
            };
        self.modal = ActiveModal::None;
        match save_result {
            Ok(()) => "Saved settings".clone_into(&mut self.status_message),
            Err(err) => {
                self.status_message = format!("Settings applied (not persisted: {err})");
            }
        }
    }

    pub(super) fn latest_persisted_preferences(
        &self,
    ) -> Option<crate::preferences::UserPreferences> {
        match &self.preferences_storage {
            PreferencesStorage::MemoryOnly => None,
            PreferencesStorage::PlatformDefault => {
                Some(crate::preferences::load_user_preferences())
            }
            #[cfg(all(not(target_arch = "wasm32"), test))]
            PreferencesStorage::File(path) => Some(crate::preferences::load_from_path(path)),
        }
    }

    pub(super) fn sync_update_prefs_from_persisted(
        &mut self,
        sync_auto_update: bool,
        sync_skipped: bool,
    ) {
        if let Some(latest) = self.latest_persisted_preferences() {
            if !self.telemetry_opt_out_unsaved {
                self.preferences.telemetry_opt_in = latest.telemetry_opt_in;
            }
            if sync_auto_update {
                self.preferences.auto_update = latest.auto_update;
            }
            if sync_skipped {
                self.preferences.skipped_update_version = latest.skipped_update_version;
            }
        }
    }

    pub(super) fn persist_preferences(
        &self,
        prefs: &crate::preferences::UserPreferences,
    ) -> Result<(), String> {
        match &self.preferences_storage {
            PreferencesStorage::MemoryOnly => Ok(()),
            PreferencesStorage::PlatformDefault => crate::preferences::save_user_preferences(prefs),
            #[cfg(all(not(target_arch = "wasm32"), test))]
            PreferencesStorage::File(path) => crate::preferences::save_to_path(path, prefs),
        }
    }

    /// Toggles and persists the `Help -> Auto-Update` preference.
    pub(crate) fn set_auto_update(&mut self, enabled: bool) {
        self.sync_update_prefs_from_persisted(false, true);
        self.preferences.auto_update = enabled;
        let save_result = self.persist_preferences(&self.preferences);
        if let Err(err) = save_result {
            self.status_message = format!("Auto-Update applied (not persisted: {err})");
        }
    }

    /// Opens the `Help -> About Crust` modal dialog when no document modal is active.
    pub(crate) fn open_about_modal(&mut self) {
        if self.modal != ActiveModal::None
            && !matches!(self.modal, ActiveModal::About | ActiveModal::CheckUpdates)
        {
            return;
        }
        self.drag = None;
        self.modal = ActiveModal::About;
    }

    /// Opens the `Help -> Check for Updates...` modal dialog when no document modal is active.
    pub(crate) fn open_check_updates_modal(&mut self) {
        if self.modal != ActiveModal::None
            && !matches!(self.modal, ActiveModal::About | ActiveModal::CheckUpdates)
        {
            return;
        }
        self.drag = None;
        #[cfg(target_arch = "wasm32")]
        {
            self.update_check = crate::updates::UpdateCheckState::WebManaged;
        }
        self.modal = ActiveModal::CheckUpdates;
    }
}
