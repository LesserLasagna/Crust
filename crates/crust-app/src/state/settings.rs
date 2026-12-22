//! Application Settings modal draft, validation, and preference application for [`PaintAppState`].

#[cfg(all(not(target_arch = "wasm32"), test))]
use std::path::PathBuf;

use crust_core::{Canvas, Color, MAX_PNG_DIMENSION};

use super::{ActiveModal, MAX_BRUSH_SIZE, MIN_BRUSH_SIZE, PaintAppState};
use crate::preferences::{
    ChromeDensity, MAX_HISTORY_LIMIT, MAX_PIXEL_GRID_ZOOM, MIN_HISTORY_LIMIT, MIN_PIXEL_GRID_ZOOM,
    UserPreferences, format_hex_rgb, parse_hex_rgb,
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
    /// Opt-in remote telemetry preference and privacy policy summary.
    Privacy,
}

impl SettingsSection {
    /// All section tabs in display order.
    pub(crate) const ALL: [Self; 4] = [Self::Canvas, Self::History, Self::Interface, Self::Privacy];

    /// Display label for this tab.
    #[must_use]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Canvas => "Canvas & Defaults",
            Self::History => "History",
            Self::Interface => "Interface",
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
pub(crate) struct SettingsDraft {
    /// Currently selected settings section tab.
    pub(crate) section: SettingsSection,
    /// Editable default canvas width text.
    pub(crate) width_text: String,
    /// Editable default canvas height text.
    pub(crate) height_text: String,
    /// Editable default background color (`#RRGGBB`).
    pub(crate) background_hex_text: String,
    /// Selected default background color kept in sync with `background_hex_text`.
    pub(crate) background_color: Color,
    /// Editable default brush size text.
    pub(crate) brush_size_text: String,
    /// Whether the pixel grid starts enabled by default.
    pub(crate) pixel_grid_default: bool,
    /// Editable pixel-grid minimum zoom multiplier (e.g. `"4.0"` for 400%).
    pub(crate) pixel_grid_min_zoom_text: String,
    /// Editable undo/redo stack capacity text.
    pub(crate) history_limit_text: String,
    /// Editable workspace chrome density mode.
    pub(crate) chrome_density: ChromeDensity,
    /// Whether shortcut badges appear on tool tiles.
    pub(crate) show_shortcut_hints: bool,
    /// Opt-in remote telemetry preference.
    pub(crate) telemetry_opt_in: bool,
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
            background_color: prefs.default_background_color,
            brush_size_text: prefs.default_brush_size.to_string(),
            pixel_grid_default: prefs.pixel_grid_default,
            pixel_grid_min_zoom_text: format!("{:.1}", prefs.pixel_grid_min_zoom),
            history_limit_text: prefs.history_limit.to_string(),
            chrome_density: prefs.chrome_density,
            show_shortcut_hints: prefs.show_shortcut_hints,
            telemetry_opt_in: prefs.telemetry_opt_in,
            error: None,
        }
    }

    /// Validates all draft fields and returns a sanitized [`UserPreferences`].
    pub(crate) fn validate(&self) -> Result<UserPreferences, String> {
        let width: u32 = self
            .width_text
            .trim()
            .parse()
            .map_err(|_| "Default width must be a positive integer (1..=16384)".to_owned())?;
        let height: u32 = self
            .height_text
            .trim()
            .parse()
            .map_err(|_| "Default height must be a positive integer (1..=16384)".to_owned())?;
        if !(1..=MAX_PNG_DIMENSION).contains(&width) || !(1..=MAX_PNG_DIMENSION).contains(&height) {
            return Err(format!(
                "Default canvas dimensions must be between 1 and {MAX_PNG_DIMENSION}"
            ));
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
            chrome_density: self.chrome_density,
            show_shortcut_hints: self.show_shortcut_hints,
            telemetry_opt_in: self.telemetry_opt_in,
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
    /// Creates a [`PaintAppState`] initialized from persisted [`UserPreferences`] and
    /// configured to persist future changes to `storage`.
    #[must_use]
    pub(crate) fn with_preferences(prefs: UserPreferences, storage: PreferencesStorage) -> Self {
        let clean = prefs.sanitized();
        let canvas = Canvas::new(
            clean.default_canvas_width,
            clean.default_canvas_height,
            clean.default_background_color,
        )
        .unwrap_or_else(|_| {
            #[expect(
                clippy::expect_used,
                reason = "fallback 800x600 canvas dimensions are compile-time valid"
            )]
            Canvas::new(
                super::DEFAULT_CANVAS_WIDTH,
                super::DEFAULT_CANVAS_HEIGHT,
                Color::WHITE,
            )
            .expect("default 800x600 canvas dimensions are valid")
        });
        let mut state = Self::with_canvas(canvas);
        state.preferences_storage = storage;
        state.apply_preferences(clean);
        state
    }

    /// Applies `prefs` to live workspace state without mutating existing canvas pixels.
    pub(crate) fn apply_preferences(&mut self, prefs: UserPreferences) {
        let clean = prefs.sanitized();
        self.style.size = clean.default_brush_size;
        self.show_pixel_grid = clean.pixel_grid_default;
        self.history.set_max_snapshots(clean.history_limit);
        self.preferences = clean;
    }

    /// Opens the `Settings...` modal dialog when no document modal is active.
    pub(crate) fn open_settings_modal(&mut self) {
        if self.modal != ActiveModal::None
            && !matches!(
                self.modal,
                ActiveModal::About | ActiveModal::CheckUpdates | ActiveModal::Settings(_)
            )
        {
            return;
        }
        self.pending_after_save = None;
        self.pending_dropped_file = None;
        self.drag = None;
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
            *draft = SettingsDraft::from_preferences(&UserPreferences::default(), section);
        }
    }

    /// Validates, applies, and persists the open `Settings...` modal draft.
    /// Keeps the modal open with an inline error if validation fails.
    pub(crate) fn confirm_settings(&mut self) {
        let validated = match &mut self.modal {
            ActiveModal::Settings(draft) => match draft.validate() {
                Ok(prefs) => prefs,
                Err(msg) => {
                    draft.error = Some(msg);
                    return;
                }
            },
            _ => return,
        };

        self.apply_preferences(validated.clone());
        let save_result = match &self.preferences_storage {
            PreferencesStorage::MemoryOnly => Ok(()),
            PreferencesStorage::PlatformDefault => {
                crate::preferences::save_user_preferences(&validated)
            }
            #[cfg(all(not(target_arch = "wasm32"), test))]
            PreferencesStorage::File(path) => crate::preferences::save_to_path(path, &validated),
        };
        self.modal = ActiveModal::None;
        match save_result {
            Ok(()) => "Saved settings".clone_into(&mut self.status_message),
            Err(err) => {
                self.status_message = format!("Settings applied (not persisted: {err})");
            }
        }
    }
}
