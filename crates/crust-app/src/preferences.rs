//! Persistent user preferences with cross-platform storage and graceful fallback.

#[cfg(not(target_arch = "wasm32"))]
use std::io::Read;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

use crust_core::{Color, DEFAULT_MAX_SNAPSHOTS, MAX_PNG_DIMENSION};

use crate::state::{DEFAULT_CANVAS_HEIGHT, DEFAULT_CANVAS_WIDTH, MAX_BRUSH_SIZE, MIN_BRUSH_SIZE};

/// Current JSON schema version written to user preferences storage.
pub const PREFERENCES_SCHEMA_VERSION: u32 = 1;
/// Minimum configurable undo/redo history capacity.
pub const MIN_HISTORY_LIMIT: usize = 1;
/// Maximum configurable undo/redo history capacity.
pub const MAX_HISTORY_LIMIT: usize = 512;
/// Minimum configurable pixel-grid zoom visibility threshold (`200%`).
pub const MIN_PIXEL_GRID_ZOOM: f32 = 2.0;
/// Maximum configurable pixel-grid zoom visibility threshold (`1600%`).
pub const MAX_PIXEL_GRID_ZOOM: f32 = 16.0;
/// Default pixel-grid zoom visibility threshold (`400%`).
pub const DEFAULT_PIXEL_GRID_ZOOM: f32 = 4.0;
/// Maximum preferences payload size read from storage (`64 KiB`).
const MAX_PREFERENCES_BYTES: u64 = 64 * 1024;
/// Maximum allowed character length for a persisted skipped update version.
pub const MAX_SKIPPED_UPDATE_VERSION_CHARS: usize = 64;

/// Sanitizes an optional skipped release version string.
///
/// Trims leading/trailing whitespace and returns `None` when empty, containing
/// control characters, or longer than [`MAX_SKIPPED_UPDATE_VERSION_CHARS`] characters.
#[must_use]
pub fn sanitize_skipped_update_version(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(char::is_control)
        || trimmed.chars().count() > MAX_SKIPPED_UPDATE_VERSION_CHARS
    {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Density mode for workspace chrome controls and tool tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChromeDensity {
    /// Default comfortable spacing and tool tile sizing.
    #[default]
    Standard,
    /// Tighter spacing and more compact tool tiles.
    Compact,
}

impl ChromeDensity {
    /// Returns the canonical serialized name (`"standard"` or `"compact"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Compact => "compact",
        }
    }

    /// Parses a persisted chrome density value, falling back to [`Self::Standard`].
    #[must_use]
    pub const fn from_str_lossy(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("compact") {
            Self::Compact
        } else {
            Self::Standard
        }
    }
}

/// Visual UI theme selectable in `Settings -> Interface` and `Settings -> Accessibility`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiTheme {
    /// Tactile pixel-terminal `Dawn × Signalis` `v1.1` theme (WCAG AA, `0px` radii, corner brackets).
    #[default]
    DawnSignalis,
    /// Legacy `Nocturne Forge` theme (`4px`/`8px` radii, violet hairlines).
    NocturneForge,
    /// High-contrast WCAG 2.1 AAA dark accessibility theme (`0px` radii, no corner brackets).
    A11yDark,
    /// High-contrast WCAG 2.1 AAA light accessibility theme (`0px` radii, no corner brackets).
    A11yLight,
}

impl UiTheme {
    /// All supported UI themes in display order.
    pub const ALL: [Self; 4] = [
        Self::DawnSignalis,
        Self::NocturneForge,
        Self::A11yDark,
        Self::A11yLight,
    ];

    /// Returns whether this theme is one of the WCAG AAA accessibility themes.
    #[must_use]
    pub const fn is_a11y(self) -> bool {
        matches!(self, Self::A11yDark | Self::A11yLight)
    }

    /// Returns the canonical serialized name (`"dawn_signalis"`, `"nocturne_forge"`,
    /// `"a11y_dark"`, or `"a11y_light"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DawnSignalis => "dawn_signalis",
            Self::NocturneForge => "nocturne_forge",
            Self::A11yDark => "a11y_dark",
            Self::A11yLight => "a11y_light",
        }
    }

    /// Returns the human-readable theme label shown in Settings.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DawnSignalis => "Dawn × Signalis",
            Self::NocturneForge => "Nocturne Forge",
            Self::A11yDark => "A11y Dark (AAA)",
            Self::A11yLight => "A11y Light (AAA)",
        }
    }

    /// Parses a persisted UI theme value, falling back to [`Self::DawnSignalis`].
    #[must_use]
    pub const fn from_str_lossy(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case(Self::NocturneForge.as_str())
            || raw.eq_ignore_ascii_case("nocturne-forge")
            || raw.eq_ignore_ascii_case("nocturne")
        {
            Self::NocturneForge
        } else if raw.eq_ignore_ascii_case(Self::A11yDark.as_str())
            || raw.eq_ignore_ascii_case("a11y-dark")
        {
            Self::A11yDark
        } else if raw.eq_ignore_ascii_case(Self::A11yLight.as_str())
            || raw.eq_ignore_ascii_case("a11y-light")
        {
            Self::A11yLight
        } else {
            Self::DawnSignalis
        }
    }
}

/// Effective runtime accessibility toggles derived from [`UserPreferences`] or a draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct AccessibilityConfig {
    /// Enforce offline proportional sans (`>= 12.0` pt floor) across all chrome labels.
    pub(crate) readable_sans: bool,
    /// Enforce `>= 28×28` pt interactive pointer and touch targets.
    pub(crate) large_targets: bool,
    /// Paint static `2.0`-pt outer focus rings (`palette.spark`), disable cursor blinking,
    /// and suppress transient `history_flash` overlays.
    pub(crate) strong_focus_and_reduced_flash: bool,
}

impl AccessibilityConfig {
    /// Resolves effective runtime flags where `master` ORs with each granular override.
    #[must_use]
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "master toggle and three independent accessibility override checkboxes"
    )]
    pub(crate) const fn from_flags(
        master: bool,
        readable_sans: bool,
        large_targets: bool,
        focus_and_reduced_flash: bool,
    ) -> Self {
        Self {
            readable_sans: master || readable_sans,
            large_targets: master || large_targets,
            strong_focus_and_reduced_flash: master || focus_and_reduced_flash,
        }
    }
}

/// Workspace panel layout selectable in `Settings -> Interface`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceLayout {
    /// `176.0` pt left sidebar holding tools, contextual options, and colors.
    #[default]
    ContextualSidebar,
    /// Slim left tool rail paired with a scrollable horizontal top context strip.
    SlimRailTopStrip,
}

impl WorkspaceLayout {
    /// All supported workspace layouts in display order.
    pub const ALL: [Self; 2] = [Self::ContextualSidebar, Self::SlimRailTopStrip];

    /// Returns the canonical serialized name (`"contextual_sidebar"` or `"slim_rail_top_strip"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ContextualSidebar => "contextual_sidebar",
            Self::SlimRailTopStrip => "slim_rail_top_strip",
        }
    }

    /// Returns the human-readable layout label shown in Settings.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ContextualSidebar => "Contextual Sidebar",
            Self::SlimRailTopStrip => "Slim Rail + Top Context Strip",
        }
    }

    /// Parses a persisted workspace layout value, falling back to [`Self::ContextualSidebar`].
    #[must_use]
    pub const fn from_str_lossy(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case(Self::SlimRailTopStrip.as_str())
            || raw.eq_ignore_ascii_case("slim-rail-top-strip")
            || raw.eq_ignore_ascii_case("slim_rail")
            || raw.eq_ignore_ascii_case("slim")
        {
            Self::SlimRailTopStrip
        } else {
            Self::ContextualSidebar
        }
    }
}

/// Persistent application preferences configured via `Settings...` (`Ctrl+,`).
#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "pixel grid, timeline, transition effects, shortcut hints, and telemetry consent are independent user toggles"
)]
pub struct UserPreferences {
    /// Default width (px) for new canvases (`1..=16384`).
    pub default_canvas_width: u32,
    /// Default height (px) for new canvases (`1..=16384`).
    pub default_canvas_height: u32,
    /// Default opaque background fill color for new canvases.
    pub default_background_color: Color,
    /// Default brush/stroke diameter in pixels (`1..=64`).
    pub default_brush_size: u16,
    /// Whether the pixel grid overlay starts enabled.
    pub pixel_grid_default: bool,
    /// Minimum viewport zoom factor (`2.0..=16.0`) at which the pixel grid renders.
    pub pixel_grid_min_zoom: f32,
    /// Maximum number of undo/redo snapshots retained (`1..=512`).
    pub history_limit: usize,
    /// Whether the miniature history timeline strip is shown.
    pub show_history_timeline: bool,
    /// Whether undo, redo, and timeline jumps briefly highlight the changed region.
    pub history_transition_effects: bool,
    /// Workspace chrome spacing mode (`Standard` or `Compact`).
    pub chrome_density: ChromeDensity,
    /// Whether keyboard shortcut badges appear on tool tiles.
    pub show_shortcut_hints: bool,
    /// Active UI color and geometry theme (`DawnSignalis`, `NocturneForge`, `A11yDark`, or `A11yLight`).
    pub theme: UiTheme,
    /// Workspace panel layout (`ContextualSidebar` or `SlimRailTopStrip`).
    pub workspace_layout: WorkspaceLayout,
    /// Master toggle enabling WCAG AAA high-contrast defaults and all accessibility overrides.
    pub accessible_ui_mode: bool,
    /// Enforce offline readable proportional sans font with a `>= 12.0` pt floor.
    pub readable_sans_font: bool,
    /// Enforce `>= 28×28` pt interactive pointer and touch targets.
    pub large_targets: bool,
    /// Enforce static `2.0`-pt outer focus rings, no cursor blink, and suppressed flash overlays.
    pub strong_focus_and_reduced_flash: bool,
    /// Opt-in remote telemetry preference (default `false`; `CRUST_TELEMETRY` env overrides).
    pub telemetry_opt_in: bool,
    /// Opt-in automatic update checking/prompting preference (default `false`).
    pub auto_update: bool,
    /// Optional release version persistently suppressed by `Skip this version`.
    pub skipped_update_version: Option<String>,
}

impl Default for UserPreferences {
    fn default() -> Self {
        Self {
            default_canvas_width: DEFAULT_CANVAS_WIDTH,
            default_canvas_height: DEFAULT_CANVAS_HEIGHT,
            default_background_color: Color::WHITE,
            default_brush_size: MIN_BRUSH_SIZE,
            pixel_grid_default: false,
            pixel_grid_min_zoom: DEFAULT_PIXEL_GRID_ZOOM,
            history_limit: DEFAULT_MAX_SNAPSHOTS,
            show_history_timeline: true,
            history_transition_effects: true,
            chrome_density: ChromeDensity::Standard,
            show_shortcut_hints: true,
            theme: UiTheme::default(),
            workspace_layout: WorkspaceLayout::default(),
            accessible_ui_mode: false,
            readable_sans_font: false,
            large_targets: false,
            strong_focus_and_reduced_flash: false,
            telemetry_opt_in: false,
            auto_update: false,
            skipped_update_version: None,
        }
    }
}

impl UserPreferences {
    /// Resolves effective runtime accessibility flags (`accessible_ui_mode` ORs with each granular flag).
    #[must_use]
    pub(crate) const fn effective_accessibility(&self) -> AccessibilityConfig {
        AccessibilityConfig::from_flags(
            self.accessible_ui_mode,
            self.readable_sans_font,
            self.large_targets,
            self.strong_focus_and_reduced_flash,
        )
    }
    /// Clamps every field to valid, finite runtime bounds.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.default_canvas_width = self.default_canvas_width.clamp(1, MAX_PNG_DIMENSION);
        self.default_canvas_height = self.default_canvas_height.clamp(1, MAX_PNG_DIMENSION);
        self.default_background_color.a = u8::MAX;
        self.default_brush_size = self
            .default_brush_size
            .clamp(MIN_BRUSH_SIZE, MAX_BRUSH_SIZE);
        self.pixel_grid_min_zoom = if self.pixel_grid_min_zoom.is_finite() {
            self.pixel_grid_min_zoom
                .clamp(MIN_PIXEL_GRID_ZOOM, MAX_PIXEL_GRID_ZOOM)
        } else {
            DEFAULT_PIXEL_GRID_ZOOM
        };
        self.history_limit = self
            .history_limit
            .clamp(MIN_HISTORY_LIMIT, MAX_HISTORY_LIMIT);
        if self.accessible_ui_mode && !self.theme.is_a11y() {
            self.accessible_ui_mode = false;
        }
        self.skipped_update_version = self
            .skipped_update_version
            .as_deref()
            .and_then(sanitize_skipped_update_version);
        self
    }

    /// Serializes preferences as pretty-printed versioned JSON.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let clean = self.clone().sanitized();
        let mut updates = serde_json::json!({
            "auto_update": clean.auto_update,
        });
        if let Some(skipped) = &clean.skipped_update_version
            && let Some(map) = updates.as_object_mut()
        {
            map.insert(
                "skipped_update_version".to_owned(),
                serde_json::Value::String(skipped.clone()),
            );
        }
        let value = serde_json::json!({
            "version": PREFERENCES_SCHEMA_VERSION,
            "canvas": {
                "default_width": clean.default_canvas_width,
                "default_height": clean.default_canvas_height,
                "default_background": format_hex_rgb(clean.default_background_color),
                "default_brush_size": clean.default_brush_size,
                "pixel_grid_default": clean.pixel_grid_default,
                "pixel_grid_min_zoom": clean.pixel_grid_min_zoom,
            },
            "history": {
                "limit": clean.history_limit,
                "show_timeline": clean.show_history_timeline,
                "transition_effects": clean.history_transition_effects,
            },
            "interface": {
                "chrome_density": clean.chrome_density.as_str(),
                "show_shortcut_hints": clean.show_shortcut_hints,
                "theme": clean.theme.as_str(),
                "workspace_layout": clean.workspace_layout.as_str(),
            },
            "accessibility": {
                "accessible_ui_mode": clean.accessible_ui_mode,
                "readable_sans_font": clean.readable_sans_font,
                "large_targets": clean.large_targets,
                "strong_focus_and_reduced_flash": clean.strong_focus_and_reduced_flash,
            },
            "privacy": {
                "telemetry_opt_in": clean.telemetry_opt_in,
            },
            "updates": updates,
        });
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_owned())
    }

    /// Parses preferences from versioned JSON (`"version": 1`) with graceful
    /// fallback to bounded defaults on malformed JSON, missing or unsupported
    /// schema versions, unknown fields, or out-of-range numbers.
    #[must_use]
    pub fn from_json_str(raw: &str) -> Self {
        let Ok(root) = serde_json::from_str::<serde_json::Value>(raw) else {
            return Self::default();
        };
        if root.get("version").and_then(serde_json::Value::as_u64)
            != Some(u64::from(PREFERENCES_SCHEMA_VERSION))
        {
            return Self::default();
        }
        let mut prefs = Self::default();
        if let Some(canvas) = root.get("canvas").and_then(serde_json::Value::as_object) {
            if let Some(w) = canvas.get("default_width").and_then(lenient_u64) {
                prefs.default_canvas_width = clamp_u64_to_u32(w, 1, MAX_PNG_DIMENSION);
            }
            if let Some(h) = canvas.get("default_height").and_then(lenient_u64) {
                prefs.default_canvas_height = clamp_u64_to_u32(h, 1, MAX_PNG_DIMENSION);
            }
            if let Some(hex) = canvas
                .get("default_background")
                .and_then(serde_json::Value::as_str)
                .and_then(parse_hex_rgb)
            {
                prefs.default_background_color = hex;
            }
            if let Some(brush) = canvas.get("default_brush_size").and_then(lenient_u64) {
                prefs.default_brush_size = clamp_u64_to_u16(brush, MIN_BRUSH_SIZE, MAX_BRUSH_SIZE);
            }
            if let Some(grid) = canvas
                .get("pixel_grid_default")
                .and_then(serde_json::Value::as_bool)
            {
                prefs.pixel_grid_default = grid;
            }
            if let Some(zoom) = canvas
                .get("pixel_grid_min_zoom")
                .and_then(serde_json::Value::as_f64)
            {
                let clamped = zoom.clamp(
                    f64::from(MIN_PIXEL_GRID_ZOOM),
                    f64::from(MAX_PIXEL_GRID_ZOOM),
                );
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "clamped strictly inside [2.0, 16.0] so narrowing f64 to f32 stays finite and in range"
                )]
                let zoom_f32 = clamped as f32;
                prefs.pixel_grid_min_zoom = zoom_f32;
            }
        }
        if let Some(history) = root.get("history") {
            if let Some(limit) = history.get("limit").and_then(lenient_u64) {
                prefs.history_limit =
                    clamp_u64_to_usize(limit, MIN_HISTORY_LIMIT, MAX_HISTORY_LIMIT);
            }
            let flag = |key: &str| history.get(key).and_then(serde_json::Value::as_bool);
            if let Some(show) = flag("show_timeline") {
                prefs.show_history_timeline = show;
            }
            if let Some(effects) = flag("transition_effects") {
                prefs.history_transition_effects = effects;
            }
        }
        if let Some(iface) = root.get("interface").and_then(serde_json::Value::as_object) {
            if let Some(density) = iface
                .get("chrome_density")
                .and_then(serde_json::Value::as_str)
            {
                prefs.chrome_density = ChromeDensity::from_str_lossy(density);
            }
            if let Some(hints) = iface
                .get("show_shortcut_hints")
                .and_then(serde_json::Value::as_bool)
            {
                prefs.show_shortcut_hints = hints;
            }
            if let Some(theme) = iface.get("theme").and_then(serde_json::Value::as_str) {
                prefs.theme = UiTheme::from_str_lossy(theme);
            }
            if let Some(layout) = iface
                .get("workspace_layout")
                .and_then(serde_json::Value::as_str)
            {
                prefs.workspace_layout = WorkspaceLayout::from_str_lossy(layout);
            }
        }
        apply_accessibility_json(&root, &mut prefs);
        if let Some(opt_in) = root
            .get("privacy")
            .and_then(|p| p.get("telemetry_opt_in"))
            .and_then(serde_json::Value::as_bool)
        {
            prefs.telemetry_opt_in = opt_in;
        }
        apply_updates_json(&root, &mut prefs);
        prefs.sanitized()
    }
}

fn apply_updates_json(root: &serde_json::Value, prefs: &mut UserPreferences) {
    if let Some(updates) = root.get("updates") {
        if let Some(auto_update) = updates
            .get("auto_update")
            .and_then(serde_json::Value::as_bool)
        {
            prefs.auto_update = auto_update;
        }
        if let Some(skipped) = updates
            .get("skipped_update_version")
            .and_then(serde_json::Value::as_str)
        {
            prefs.skipped_update_version = sanitize_skipped_update_version(skipped);
        }
    }
}

fn apply_accessibility_json(root: &serde_json::Value, prefs: &mut UserPreferences) {
    if let Some(a11y) = root
        .get("accessibility")
        .and_then(serde_json::Value::as_object)
    {
        let flag = |key: &str| a11y.get(key).and_then(serde_json::Value::as_bool);
        if let Some(v) = flag("accessible_ui_mode") {
            prefs.accessible_ui_mode = v;
        }
        if let Some(v) = flag("readable_sans_font") {
            prefs.readable_sans_font = v;
        }
        if let Some(v) = flag("large_targets") {
            prefs.large_targets = v;
        }
        if let Some(v) = flag("strong_focus_and_reduced_flash") {
            prefs.strong_focus_and_reduced_flash = v;
        }
    }
}

/// Reads a stored integer so out-of-range values clamp to the field bounds
/// instead of being discarded like a malformed value: negative integers map to
/// `0` and integers above `u64::MAX` to `u64::MAX`. Such integers, `-0`, and
/// whole numbers written as floats (`120.0`) reach `serde_json` as whole floats
/// and keep their value; fractional values stay malformed.
fn lenient_u64(value: &serde_json::Value) -> Option<u64> {
    if let Some(exact) = value.as_u64() {
        return Some(exact);
    }
    let float = value.as_f64()?;
    let whole = float.is_finite() && float.fract() == 0.0;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "float-to-integer `as` saturates: negatives become 0 and values above u64::MAX become u64::MAX"
    )]
    let saturated = float as u64;
    whole.then_some(saturated)
}

fn clamp_u64_to_u32(val: u64, min: u32, max: u32) -> u32 {
    let clamped = val.clamp(u64::from(min), u64::from(max));
    u32::try_from(clamped).unwrap_or(max)
}

fn clamp_u64_to_u16(val: u64, min: u16, max: u16) -> u16 {
    let clamped = val.clamp(u64::from(min), u64::from(max));
    u16::try_from(clamped).unwrap_or(max)
}

fn clamp_u64_to_usize(val: u64, min: usize, max: usize) -> usize {
    let clamped = val.clamp(min as u64, max as u64);
    usize::try_from(clamped).unwrap_or(max)
}

/// Formats an opaque RGB color as `#RRGGBB`.
#[must_use]
pub fn format_hex_rgb(color: Color) -> String {
    color.to_hex_rgb()
}

/// Parses an `#RRGGBB` (or `RRGGBB`) hex string into an opaque [`Color`].
#[must_use]
pub fn parse_hex_rgb(raw: &str) -> Option<Color> {
    Color::from_hex_rgb(raw)
}

/// Resolves the platform user preferences file path from environment variables,
/// ignoring relative directory roots so preferences never depend on the working directory.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
fn default_preferences_path_from<S: Into<std::ffi::OsString>>(
    mut lookup: impl FnMut(&str) -> Option<S>,
) -> Option<PathBuf> {
    let absolute_dir = |val: Option<S>| -> Option<PathBuf> {
        let raw: std::ffi::OsString = val?.into();
        if raw.is_empty() {
            return None;
        }
        let dir = PathBuf::from(raw);
        dir.is_absolute().then_some(dir)
    };
    #[cfg(windows)]
    {
        if let Some(appdata) = absolute_dir(lookup("APPDATA")) {
            return Some(appdata.join("crust").join("preferences.json"));
        }
        absolute_dir(lookup("USERPROFILE"))
            .map(|home| home.join(".config").join("crust").join("preferences.json"))
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = absolute_dir(lookup("XDG_CONFIG_HOME")) {
            return Some(xdg.join("crust").join("preferences.json"));
        }
        absolute_dir(lookup("HOME"))
            .map(|home| home.join(".config").join("crust").join("preferences.json"))
    }
}

/// Returns the default desktop preferences file path for the current user environment.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn default_preferences_path() -> Option<PathBuf> {
    // `var_os` keeps non-UTF-8 roots instead of silently falling through to another store.
    default_preferences_path_from(|key| std::env::var_os(key))
}

/// Opens `path` for reading without waiting for a writer when it is a FIFO.
///
/// On Linux targets that use the generic `O_NONBLOCK` value (all but MIPS and
/// SPARC) the open is non-blocking, so a preferences file swapped for a FIFO
/// after the caller's regular-file check cannot stall startup. Elsewhere this is
/// a plain open and only the caller's checks apply.
#[cfg(not(target_arch = "wasm32"))]
fn open_without_blocking(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(all(
        target_os = "linux",
        not(any(
            target_arch = "mips",
            target_arch = "mips32r6",
            target_arch = "mips64",
            target_arch = "mips64r6",
            target_arch = "sparc",
            target_arch = "sparc64",
        ))
    ))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        /// Generic Linux `O_NONBLOCK`; reads of a regular file are unaffected by it.
        const O_NONBLOCK: i32 = 0o4000;
        options.custom_flags(O_NONBLOCK);
    }
    options.open(path)
}

/// Loads user preferences from `path`, falling back cleanly to defaults when the
/// file is missing, not a regular file, oversized, unreadable, or corrupt.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn load_from_path(path: &Path) -> UserPreferences {
    // Opening a FIFO with no writer blocks, so only regular files are read. The
    // check on the opened handle covers a file swapped after the path check.
    if !std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) {
        return UserPreferences::default();
    }
    let Ok(file) = open_without_blocking(path) else {
        return UserPreferences::default();
    };
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return UserPreferences::default();
    }
    let mut raw = String::new();
    let Ok(read) = file
        .take(MAX_PREFERENCES_BYTES + 1)
        .read_to_string(&mut raw)
    else {
        return UserPreferences::default();
    };
    if read as u64 > MAX_PREFERENCES_BYTES {
        return UserPreferences::default();
    }
    UserPreferences::from_json_str(&raw)
}

/// How [`write_private_atomic_file`] treats the parent directory on Unix.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirPrivacy {
    /// Leave the directory permissions alone (caller-chosen locations).
    Unchanged,
    /// Restrict a plain directory to `0o700`; leave a symlinked one alone.
    Preferred,
    /// Restrict a plain directory to `0o700` and refuse to write through a symlinked
    /// one, whose target could stay writable by other users.
    Required,
}

/// Atomically writes `bytes` to `path` via an exclusively created (`create_new`)
/// private (`0o600` on Unix) temporary file in `path`'s parent directory, removing
/// the temporary file on write, sync, or rename failure.
///
/// # Errors
///
/// Returns an [`std::io::Error`] if the parent directory cannot be created or if
/// creating, writing, flushing/syncing, or renaming the temporary file fails.
/// With [`DirPrivacy::Required`] on Unix it also fails, before writing anything, when
/// the parent is not a plain directory or cannot be restricted to `0o700`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_private_atomic_file(
    path: &Path,
    bytes: &[u8],
    prefix: &str,
    sync_file: bool,
    dir_privacy: DirPrivacy,
) -> std::io::Result<()> {
    use std::io::Write;

    let (parent, has_explicit_parent) = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => (dir, true),
        _ => (Path::new("."), false),
    };
    if has_explicit_parent {
        std::fs::create_dir_all(parent)?;
        #[cfg(unix)]
        if dir_privacy != DirPrivacy::Unchanged {
            use std::os::unix::fs::PermissionsExt;
            // `set_permissions` follows symlinks: never re-mode the target of a
            // symlinked directory, which may be an unrelated shared location.
            let is_real_dir =
                std::fs::symlink_metadata(parent).is_ok_and(|meta| meta.file_type().is_dir());
            if !is_real_dir {
                if dir_privacy == DirPrivacy::Required {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "refusing to write through a directory that is not a plain private directory",
                    ));
                }
                tracing::warn!(
                    "directory is not a plain directory (symlink or unreadable); permissions unchanged"
                );
            } else if let Err(err) =
                std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))
            {
                if dir_privacy == DirPrivacy::Required {
                    return Err(err);
                }
                tracing::warn!("could not set private permissions on directory: {err}");
            }
        }
        #[cfg(not(unix))]
        let _ = dir_privacy;
    }

    let tmp_name = format!(
        ".{prefix}.{}.{}.tmp",
        std::process::id(),
        uuid::Uuid::new_v4().as_simple()
    );
    let tmp_path = parent.join(tmp_name);
    let write_res = (|| -> std::io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp_path)?;
        file.write_all(bytes)?;
        if sync_file {
            file.sync_all()?;
        } else {
            file.flush()?;
        }
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

/// Saves `prefs` atomically to `path`, creating parent directories as needed.
///
/// # Errors
///
/// Returns an error string if the directory cannot be created or the file cannot
/// be written or renamed into place.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_to_path(path: &Path, prefs: &UserPreferences) -> Result<(), String> {
    save_preferences_file(path, prefs, DirPrivacy::Unchanged)
}

/// Saves `prefs` like [`save_to_path`] and makes the parent directory private
/// (`0o700` on Unix), so other local users cannot replace the stored telemetry
/// consent through a group- or world-writable configuration directory. Only for
/// a directory the application owns, such as the per-user `crust` config directory.
///
/// # Errors
///
/// Returns an error string if the directory cannot be created or the file cannot
/// be written or renamed into place.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save_to_private_dir(path: &Path, prefs: &UserPreferences) -> Result<(), String> {
    save_preferences_file(path, prefs, DirPrivacy::Preferred)
}

#[cfg(not(target_arch = "wasm32"))]
fn save_preferences_file(
    path: &Path,
    prefs: &UserPreferences,
    dir_privacy: DirPrivacy,
) -> Result<(), String> {
    let payload = prefs.to_json_string();
    write_private_atomic_file(path, payload.as_bytes(), "preferences", true, dir_privacy)
        .map_err(|err| format!("Could not save preferences file: {err}"))
}

/// Loads user preferences from the default platform location (desktop file or
/// browser `localStorage`), falling back cleanly to [`UserPreferences::default`].
#[must_use]
pub fn load_user_preferences() -> UserPreferences {
    #[cfg(not(target_arch = "wasm32"))]
    {
        default_preferences_path()
            .map_or_else(UserPreferences::default, |path| load_from_path(&path))
    }
    #[cfg(target_arch = "wasm32")]
    {
        web_storage::read_preferences_json()
            .filter(|raw| raw.len() as u64 <= MAX_PREFERENCES_BYTES)
            .as_deref()
            .map_or_else(UserPreferences::default, UserPreferences::from_json_str)
    }
}

/// Saves `prefs` to the default platform location (desktop file or browser `localStorage`).
///
/// # Errors
///
/// Returns an error string when the platform storage backend rejects the write.
pub fn save_user_preferences(prefs: &UserPreferences) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = default_preferences_path()
            .ok_or_else(|| "Could not determine user config directory".to_owned())?;
        save_to_private_dir(&path, prefs)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let payload = prefs.to_json_string();
        if web_storage::write_preferences_json(&payload) {
            Ok(())
        } else {
            Err(
                "Browser localStorage is unavailable; preferences apply to this session only"
                    .to_owned(),
            )
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web_storage {
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen(inline_js = r#"
const PREFS_KEY = "crust.preferences.v1";

export function read_preferences_json() {
  try {
    if (typeof window === "undefined" || !window.localStorage) return null;
    return window.localStorage.getItem(PREFS_KEY);
  } catch {
    return null;
  }
}

export function write_preferences_json(payload) {
  try {
    if (typeof window === "undefined" || !window.localStorage) return false;
    window.localStorage.setItem(PREFS_KEY, String(payload));
    return true;
  } catch {
    return false;
  }
}
"#)]
    extern "C" {
        pub(super) fn read_preferences_json() -> Option<String>;
        pub(super) fn write_preferences_json(payload: &str) -> bool;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ChromeDensity, DEFAULT_PIXEL_GRID_ZOOM, MAX_HISTORY_LIMIT, MIN_HISTORY_LIMIT, UiTheme,
        UserPreferences, WorkspaceLayout, format_hex_rgb, parse_hex_rgb,
    };
    use crust_core::{Color, MAX_PNG_DIMENSION};

    #[test]
    fn json_round_trip_preserves_custom_preferences() {
        let custom = UserPreferences {
            default_canvas_width: 1024,
            default_canvas_height: 768,
            default_background_color: Color::rgb(0x13, 0x17, 0x26),
            default_brush_size: 8,
            pixel_grid_default: true,
            pixel_grid_min_zoom: 8.0,
            history_limit: 120,
            show_history_timeline: false,
            history_transition_effects: false,
            chrome_density: ChromeDensity::Compact,
            show_shortcut_hints: false,
            theme: UiTheme::A11yDark,
            workspace_layout: WorkspaceLayout::SlimRailTopStrip,
            accessible_ui_mode: true,
            readable_sans_font: true,
            large_targets: true,
            strong_focus_and_reduced_flash: true,
            telemetry_opt_in: true,
            auto_update: true,
            skipped_update_version: Some("0.2.0".to_owned()),
        };
        let encoded = custom.to_json_string();
        let decoded = UserPreferences::from_json_str(&encoded);
        assert_eq!(decoded, custom);
    }

    #[test]
    fn legacy_v1_json_without_theme_defaults_to_dawn_signalis() {
        let legacy = r#"{
            "version": 1,
            "interface": {
                "chrome_density": "compact",
                "show_shortcut_hints": false
            }
        }"#;
        let parsed = UserPreferences::from_json_str(legacy);
        assert_eq!(parsed.chrome_density, ChromeDensity::Compact);
        assert!(!parsed.show_shortcut_hints);
        assert_eq!(parsed.theme, UiTheme::DawnSignalis);
        assert_eq!(
            UiTheme::from_str_lossy("nocturne_forge"),
            UiTheme::NocturneForge
        );
        assert_eq!(
            UiTheme::from_str_lossy("nocturne-forge"),
            UiTheme::NocturneForge
        );
        assert_eq!(UiTheme::from_str_lossy("unknown"), UiTheme::DawnSignalis);
    }

    #[test]
    fn corrupt_missing_and_out_of_range_json_fall_back_safely() {
        assert_eq!(
            UserPreferences::from_json_str("not json{"),
            UserPreferences::default()
        );
        assert_eq!(
            UserPreferences::from_json_str("{}"),
            UserPreferences::default()
        );
        // Missing or unsupported schema version never falls through (even with telemetry_opt_in).
        assert_eq!(
            UserPreferences::from_json_str(r#"{"privacy":{"telemetry_opt_in":true}}"#),
            UserPreferences::default()
        );
        assert_eq!(
            UserPreferences::from_json_str(
                r#"{"version":2,"privacy":{"telemetry_opt_in":true},"canvas":{"default_width":320}}"#
            ),
            UserPreferences::default()
        );

        let clamped = UserPreferences::from_json_str(
            r#"{
                "version": 1,
                "canvas": {
                    "default_width": 0,
                    "default_height": 5000000000,
                    "default_background": "invalid",
                    "default_brush_size": 65536,
                    "pixel_grid_min_zoom": 0.5
                },
                "history": { "limit": 4294967296 },
                "interface": { "chrome_density": "unknown" }
            }"#,
        );
        assert_eq!(clamped.default_canvas_width, 1);
        assert_eq!(clamped.default_canvas_height, MAX_PNG_DIMENSION);
        assert_eq!(clamped.default_background_color, Color::WHITE);
        assert_eq!(clamped.default_brush_size, 64);
        assert!((clamped.pixel_grid_min_zoom - 2.0).abs() < f32::EPSILON);
        assert_eq!(clamped.history_limit, MAX_HISTORY_LIMIT);
        assert_eq!(clamped.chrome_density, ChromeDensity::Standard);

        let non_finite = UserPreferences {
            pixel_grid_min_zoom: f32::NAN,
            history_limit: 0,
            show_history_timeline: false,
            history_transition_effects: false,
            ..UserPreferences::default()
        }
        .sanitized();
        assert!((non_finite.pixel_grid_min_zoom - DEFAULT_PIXEL_GRID_ZOOM).abs() < f32::EPSILON);
        assert_eq!(non_finite.history_limit, MIN_HISTORY_LIMIT);
    }

    #[test]
    fn hex_rgb_format_and_parse_round_trip() {
        let color = Color::rgb(0xFC, 0x61, 0x83);
        assert_eq!(format_hex_rgb(color), "#FC6183");
        assert_eq!(parse_hex_rgb("#fc6183"), Some(color));
        assert_eq!(parse_hex_rgb("FC6183"), Some(color));
        assert_eq!(parse_hex_rgb("#12345"), None);
        assert_eq!(parse_hex_rgb("#ZZZZZZ"), None);
        assert_eq!(parse_hex_rgb("#+F0000"), None);
        assert_eq!(parse_hex_rgb("#00+F00"), None);
        assert_eq!(parse_hex_rgb("#ééé"), None);

        let huge_zoom = UserPreferences::from_json_str(
            r#"{"version":1,"canvas":{"pixel_grid_min_zoom":1e300}}"#,
        );
        assert!((huge_zoom.pixel_grid_min_zoom - 16.0).abs() < f32::EPSILON);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn desktop_path_resolution_and_file_persistence_round_trip() {
        use super::{default_preferences_path_from, load_from_path, save_to_path};

        #[cfg(not(windows))]
        {
            let xdg = default_preferences_path_from(|key| {
                (key == "XDG_CONFIG_HOME").then(|| "/tmp/xdg-cfg".to_owned())
            });
            assert_eq!(
                xdg.as_deref(),
                Some(std::path::Path::new("/tmp/xdg-cfg/crust/preferences.json"))
            );
            let home = default_preferences_path_from(|key| {
                (key == "HOME").then(|| "/tmp/home-user".to_owned())
            });
            assert_eq!(
                home.as_deref(),
                Some(std::path::Path::new(
                    "/tmp/home-user/.config/crust/preferences.json"
                ))
            );
            let rel_xdg = default_preferences_path_from(|key| match key {
                "XDG_CONFIG_HOME" => Some(".config".to_owned()),
                "HOME" => Some("/tmp/home-user".to_owned()),
                _ => None,
            });
            assert_eq!(
                rel_xdg.as_deref(),
                Some(std::path::Path::new(
                    "/tmp/home-user/.config/crust/preferences.json"
                ))
            );
        }
        assert!(default_preferences_path_from(|_| None::<String>).is_none());

        // A non-UTF-8 config root is kept instead of falling through to HOME.
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            let raw = std::ffi::OsString::from_vec(b"/tmp/crust-\xff".to_vec());
            let resolved = default_preferences_path_from(|key| match key {
                "XDG_CONFIG_HOME" => Some(raw.clone()),
                "HOME" => Some("/home/crust".into()),
                _ => None,
            });
            assert_eq!(
                resolved,
                Some(
                    std::path::PathBuf::from(raw)
                        .join("crust")
                        .join("preferences.json")
                )
            );
        }

        let base = std::env::temp_dir().join(format!("crust-prefs-test-{}", std::process::id()));
        let path = base.join("nested").join("preferences.json");
        let _ = std::fs::remove_dir_all(&base);

        // Missing file falls back cleanly to defaults.
        assert_eq!(load_from_path(&path), UserPreferences::default());

        let prefs = UserPreferences {
            default_canvas_width: 320,
            default_canvas_height: 240,
            default_brush_size: 4,
            pixel_grid_default: true,
            history_limit: 25,
            show_history_timeline: false,
            history_transition_effects: false,
            chrome_density: ChromeDensity::Compact,
            show_shortcut_hints: false,
            ..UserPreferences::default()
        };
        save_to_path(&path, &prefs).expect("save preferences");
        assert_eq!(load_from_path(&path), prefs);

        // Corrupt file falls back cleanly without panicking.
        std::fs::write(&path, "{{corrupt").expect("write corrupt");
        assert_eq!(load_from_path(&path), UserPreferences::default());

        // Oversized file falls back cleanly.
        std::fs::write(&path, vec![b' '; 70 * 1024]).expect("write oversized");
        assert_eq!(load_from_path(&path), UserPreferences::default());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn negative_numbers_clamp_and_non_regular_files_fall_back_without_blocking() {
        use super::load_from_path;

        let base =
            std::env::temp_dir().join(format!("crust-prefs-odd-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("nested")).expect("create test directory");
        let path = base.join("nested").join("preferences.json");

        // Negative stored integers clamp to each field minimum instead of resetting.
        std::fs::write(
            &path,
            r#"{"version":1,"canvas":{"default_width":-5,"default_height":-9223372036854775809,"default_brush_size":-0},"history":{"limit":-9}}"#,
        )
        .expect("write negatives");
        let negative = load_from_path(&path);
        assert_eq!(negative.default_canvas_width, 1);
        assert_eq!(negative.default_canvas_height, 1);
        // Fractional values, however small, stay malformed and keep the default.
        for raw in ["-2.5", "-1e-16", "12.5"] {
            let fractional = UserPreferences::from_json_str(&format!(
                r#"{{"version":1,"history":{{"limit":{raw}}}}}"#
            ));
            assert_eq!(
                fractional.history_limit,
                UserPreferences::default().history_limit,
                "{raw}"
            );
        }
        // Whole numbers written as floats keep their value.
        for raw in ["120.0", "12e1"] {
            let whole = UserPreferences::from_json_str(&format!(
                r#"{{"version":1,"history":{{"limit":{raw}}}}}"#
            ));
            assert_eq!(whole.history_limit, 120, "{raw}");
        }
        // Integers beyond `u64` clamp to the field maximum.
        for raw in ["18446744073709551616", "1e30"] {
            let huge = UserPreferences::from_json_str(&format!(
                r#"{{"version":1,"history":{{"limit":{raw}}}}}"#
            ));
            assert_eq!(huge.history_limit, MAX_HISTORY_LIMIT, "{raw}");
        }
        assert_eq!(negative.default_brush_size, crate::state::MIN_BRUSH_SIZE);
        assert_eq!(negative.history_limit, MIN_HISTORY_LIMIT);

        // A directory in place of the file is not read.
        assert_eq!(load_from_path(&base), UserPreferences::default());

        // A FIFO in place of the file must not block startup (no writer ever opens it).
        #[cfg(unix)]
        {
            let fifo = base.join("nested").join("fifo.json");
            let mut mkfifo = std::process::Command::new("mkfifo")
                .arg(&fifo)
                .spawn()
                .expect("spawn mkfifo");
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while mkfifo.try_wait().expect("poll mkfifo").is_none() {
                if std::time::Instant::now() >= deadline {
                    let _ = mkfifo.kill();
                    let _ = mkfifo.wait();
                    panic!("mkfifo did not exit");
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(fifo.exists());
            assert_eq!(load_from_path(&fifo), UserPreferences::default());

            // The open itself returns at once on Linux, which covers a FIFO
            // swapped in after the regular-file check; the handle check then
            // rejects it. A worker thread bounds the wait if it ever blocks.
            #[cfg(all(
                target_os = "linux",
                any(target_arch = "x86_64", target_arch = "aarch64")
            ))]
            {
                let (done, opened) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let is_file = super::open_without_blocking(&fifo)
                        .and_then(|file| file.metadata())
                        .map(|meta| meta.is_file());
                    let _ = done.send(is_file.ok());
                });
                let result = opened.recv_timeout(std::time::Duration::from_secs(10));
                assert_eq!(result, Ok(Some(false)), "open blocked or failed");
            }
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn platform_save_makes_a_group_writable_config_directory_private() {
        use std::os::unix::fs::PermissionsExt;

        use super::{load_from_path, save_to_path, save_to_private_dir};

        let base =
            std::env::temp_dir().join(format!("crust-prefs-mode-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("crust");
        std::fs::create_dir_all(&dir).expect("create config directory");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777))
            .expect("loosen directory");
        let path = dir.join("preferences.json");
        let mode = |target: &std::path::Path| {
            std::fs::metadata(target)
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777
        };

        // The generic path writer leaves a caller-chosen directory alone.
        save_to_path(&path, &UserPreferences::default()).expect("plain save");
        assert_eq!(mode(&dir), 0o777);

        let prefs = UserPreferences {
            telemetry_opt_in: true,
            ..UserPreferences::default()
        };
        save_to_private_dir(&path, &prefs).expect("private save");
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&path), 0o600);
        assert_eq!(load_from_path(&path), prefs);

        // A symlinked config directory keeps its target's permissions; the save still works.
        let shared = base.join("shared");
        std::fs::create_dir_all(&shared).expect("create shared directory");
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o775))
            .expect("set shared mode");
        let link = base.join("linked");
        std::os::unix::fs::symlink(&shared, &link).expect("create symlink");
        let linked_path = link.join("preferences.json");
        save_to_private_dir(&linked_path, &prefs).expect("save through symlink");
        assert_eq!(mode(&shared), 0o775);
        assert_eq!(load_from_path(&linked_path), prefs);

        // A writer that requires a private directory refuses the symlink outright.
        let refused = super::write_private_atomic_file(
            &link.join("session.json"),
            b"{}",
            "session",
            false,
            super::DirPrivacy::Required,
        );
        assert_eq!(
            refused.map_err(|err| err.kind()),
            Err(std::io::ErrorKind::PermissionDenied)
        );
        assert!(!shared.join("session.json").exists());
        assert_eq!(mode(&shared), 0o775);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn auto_update_preference_defaults_false_and_round_trips() {
        let defaults = UserPreferences::default();
        assert!(!defaults.auto_update);

        let prefs = UserPreferences {
            auto_update: true,
            ..UserPreferences::default()
        };
        let json = prefs.to_json_string();
        assert!(json.contains("\"auto_update\": true"));
        let parsed = UserPreferences::from_json_str(&json);
        assert!(parsed.auto_update);

        let malformed = r#"{"version": 1, "updates": {"auto_update": "yes"}}"#;
        assert!(!UserPreferences::from_json_str(malformed).auto_update);
    }

    #[test]
    fn skipped_update_version_omits_when_none_and_sanitizes() {
        let defaults = UserPreferences::default();
        assert_eq!(defaults.skipped_update_version, None);
        let default_json = defaults.to_json_string();
        assert!(!default_json.contains("skipped_update_version"));

        // Legacy v1 JSON without "updates" or "skipped_update_version" parses cleanly.
        let legacy = r#"{"version": 1, "canvas": {"default_width": 640}}"#;
        assert_eq!(
            UserPreferences::from_json_str(legacy).skipped_update_version,
            None
        );

        // Trimmed valid version round-trips under "updates".
        let trimmed = UserPreferences {
            skipped_update_version: Some("  v0.2.0  ".to_owned()),
            ..UserPreferences::default()
        };
        let encoded = trimmed.to_json_string();
        assert!(encoded.contains("\"skipped_update_version\": \"v0.2.0\""));
        assert_eq!(
            UserPreferences::from_json_str(&encoded).skipped_update_version,
            Some("v0.2.0".to_owned())
        );

        // Empty, whitespace-only, control characters, and over-length strings normalize to None.
        let too_long = "1".repeat(super::MAX_SKIPPED_UPDATE_VERSION_CHARS + 1);
        for bad in ["", "   \t ", "0.2.0\n1", "0.2.0\x07", too_long.as_str()] {
            let sanitized = UserPreferences {
                skipped_update_version: Some(bad.to_owned()),
                ..UserPreferences::default()
            }
            .sanitized();
            assert_eq!(sanitized.skipped_update_version, None, "bad value: {bad:?}");
        }

        // Exact max length is preserved.
        let exact_max = "a".repeat(super::MAX_SKIPPED_UPDATE_VERSION_CHARS);
        let exact_prefs = UserPreferences {
            skipped_update_version: Some(exact_max.clone()),
            ..UserPreferences::default()
        }
        .sanitized();
        assert_eq!(exact_prefs.skipped_update_version, Some(exact_max));

        // Non-string JSON values fall back gracefully to None.
        for bad_json in [
            r#"{"version": 1, "updates": {"skipped_update_version": null}}"#,
            r#"{"version": 1, "updates": {"skipped_update_version": 20}}"#,
            r#"{"version": 1, "updates": {"skipped_update_version": true}}"#,
            r#"{"version": 1, "updates": {"skipped_update_version": ["0.2.0"]}}"#,
            r#"{"version": 1, "updates": {"skipped_update_version": "0.2.0\u0000"}}"#,
        ] {
            assert_eq!(
                UserPreferences::from_json_str(bad_json).skipped_update_version,
                None,
                "bad json: {bad_json}"
            );
        }
    }
}
