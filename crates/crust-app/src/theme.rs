//! Centralized design tokens, themes (`Dawn × Signalis` `v1.1`, `Nocturne Forge`,
//! `A11y Dark (AAA)`, and `A11y Light (AAA)`), sharp pixel geometry helpers, and `egui` visuals.

use crate::preferences::{AccessibilityConfig, UiTheme};

/// Key used to store the active [`AppliedVisualState`] inside `egui::Context` temporary memory.
const ACTIVE_VISUAL_STATE_KEY: &str = "crust_active_visual_state";

/// Minimum interactive target edge (pt) when `large_targets` is enabled.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const LARGE_TARGET_MIN: f32 = 28.0;

/// Minimum font size (pt) for chrome labels when `readable_sans` is enabled.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const READABLE_SANS_MIN_PT: f32 = 12.0;

/// Static outer focus ring width (pt) when `strong_focus_and_reduced_flash` is enabled.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const FOCUS_RING_WIDTH: f32 = 2.0;

/// Clearance (pt) reserved around scrollable controls so outer focus rings remain unclipped.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const FOCUS_SCROLL_CLEARANCE: f32 = FOCUS_RING_WIDTH + 1.0;

/// Combined theme and accessibility runtime visual state applied to an `egui::Context`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct AppliedVisualState {
    /// Active UI theme.
    pub(crate) theme: UiTheme,
    /// Active accessibility overrides.
    pub(crate) a11y: AccessibilityConfig,
}

/// Concrete color and geometry tokens for one UI theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct ThemePalette {
    /// Whether this palette uses dark polarity (`true` for dark themes, `false` for light themes).
    pub(crate) dark_mode: bool,
    /// Base ground surface for top menu bar, status bar, and primary shell chrome.
    pub(crate) ground: egui::Color32,
    /// Elevated panel surface for sidebars, buttons, and modal windows.
    pub(crate) panel: egui::Color32,
    /// Deep viewport backdrop behind the canvas.
    pub(crate) viewport: egui::Color32,
    /// Elevated fill for hovered menu triggers, dropdown items, and timeline tiles.
    pub(crate) surface_hover: egui::Color32,
    /// Primary high-contrast foreground text.
    pub(crate) text: egui::Color32,
    /// Secondary muted label text.
    pub(crate) text_secondary: egui::Color32,
    /// High-contrast foreground text placed on solid accent fills (e.g., `accent_coral`).
    pub(crate) text_inverse: egui::Color32,
    /// Signature `1px` hairline border color.
    pub(crate) border_violet: egui::Color32,
    /// Muted structural divider for resting tool tiles and chrome hairlines.
    pub(crate) border_subtle: egui::Color32,
    /// Soft lavender hover and secondary accent.
    pub(crate) accent_lavender: egui::Color32,
    /// Active selection and primary call-to-action coral accent.
    pub(crate) accent_coral: egui::Color32,
    /// Warm spark gold for uppercase sidebar section headers and active reticles.
    pub(crate) spark: egui::Color32,
    /// Steel blue for links and right-aligned monospace shortcut hints.
    pub(crate) steel: egui::Color32,
    /// Live/clean semantic status accent.
    pub(crate) status_live: egui::Color32,
    /// Waiting/modified semantic status accent.
    pub(crate) status_waiting: egui::Color32,
    /// Error semantic status accent (WCAG AA/AAA on ground and panel surfaces).
    pub(crate) status_error: egui::Color32,
    /// Corner radius in logical pixels for buttons, menus, and input frames.
    pub(crate) radius_frame: u8,
    /// Corner radius in logical pixels for modal windows.
    pub(crate) radius_modal: u8,
    /// Whether active tool tiles, modals, and canvas viewport draw L-reticle corner brackets.
    pub(crate) use_corner_brackets: bool,
}

impl ThemePalette {
    /// Returns the legacy `Nocturne Forge` palette matching module-level constants.
    #[must_use]
    pub(crate) const fn nocturne_forge() -> Self {
        Self {
            dark_mode: true,
            ground: GROUND,
            panel: PANEL,
            viewport: VIEWPORT,
            surface_hover: SURFACE_HOVER,
            text: TEXT,
            text_secondary: TEXT_SECONDARY,
            text_inverse: VIEWPORT,
            border_violet: BORDER_VIOLET,
            border_subtle: BORDER_SUBTLE,
            accent_lavender: ACCENT_LAVENDER,
            accent_coral: ACCENT_CORAL,
            spark: SPARK,
            steel: STEEL,
            status_live: STATUS_LIVE,
            status_waiting: STATUS_WAITING,
            status_error: STATUS_ERROR,
            radius_frame: RADIUS_FRAME,
            radius_modal: RADIUS_MODAL,
            use_corner_brackets: false,
        }
    }

    /// Returns the `Dawn × Signalis` `v1.1` WCAG AA pixel-terminal palette.
    #[must_use]
    pub(crate) const fn dawn_signalis() -> Self {
        Self {
            dark_mode: true,
            ground: egui::Color32::from_rgb(0x16, 0x19, 0x25),
            panel: egui::Color32::from_rgb(0x1f, 0x24, 0x36),
            viewport: egui::Color32::from_rgb(0x0d, 0x10, 0x1a),
            surface_hover: egui::Color32::from_rgb(0x2c, 0x32, 0x4b),
            text: egui::Color32::from_rgb(0xe8, 0xec, 0xf5),
            text_secondary: egui::Color32::from_rgb(0x9e, 0xa6, 0xbe),
            text_inverse: egui::Color32::from_rgb(0x0d, 0x10, 0x1a),
            border_violet: egui::Color32::from_rgb(0x68, 0x72, 0x96),
            border_subtle: egui::Color32::from_rgb(0x32, 0x39, 0x52),
            accent_lavender: egui::Color32::from_rgb(0xa7, 0xa1, 0xdb),
            accent_coral: egui::Color32::from_rgb(0xfc, 0x61, 0x83),
            spark: egui::Color32::from_rgb(0xfe, 0xe4, 0x84),
            steel: egui::Color32::from_rgb(0x7c, 0xab, 0xcc),
            status_live: egui::Color32::from_rgb(0xe1, 0xe4, 0x9e),
            status_waiting: egui::Color32::from_rgb(0xff, 0xa4, 0x4e),
            status_error: egui::Color32::from_rgb(0xff, 0x66, 0x7a),
            radius_frame: 0,
            radius_modal: 0,
            use_corner_brackets: true,
        }
    }

    /// Returns the Figma Page `08` WCAG 2.1 AAA dark accessibility palette.
    #[must_use]
    pub(crate) const fn a11y_dark() -> Self {
        Self {
            dark_mode: true,
            ground: egui::Color32::from_rgb(0x0b, 0x0d, 0x14),
            panel: egui::Color32::from_rgb(0x12, 0x16, 0x22),
            viewport: egui::Color32::from_rgb(0x05, 0x06, 0x0a),
            surface_hover: egui::Color32::from_rgb(0x1d, 0x23, 0x38),
            text: egui::Color32::from_rgb(0xff, 0xff, 0xff),
            text_secondary: egui::Color32::from_rgb(0xc5, 0xcd, 0xe0),
            text_inverse: egui::Color32::from_rgb(0x05, 0x06, 0x0a),
            border_violet: egui::Color32::from_rgb(0x9a, 0xa8, 0xff),
            border_subtle: egui::Color32::from_rgb(0x76, 0x81, 0xa3),
            accent_lavender: egui::Color32::from_rgb(0xb8, 0xc2, 0xff),
            accent_coral: egui::Color32::from_rgb(0xff, 0x6b, 0x81),
            spark: egui::Color32::from_rgb(0xff, 0xe6, 0x6d),
            steel: egui::Color32::from_rgb(0x7f, 0xd4, 0xff),
            status_live: egui::Color32::from_rgb(0x9e, 0xf0, 0x7a),
            status_waiting: egui::Color32::from_rgb(0xff, 0xb8, 0x4d),
            status_error: egui::Color32::from_rgb(0xff, 0x7a, 0x8a),
            radius_frame: 0,
            radius_modal: 0,
            use_corner_brackets: false,
        }
    }

    /// Returns the Figma Page `08` WCAG 2.1 AAA light accessibility palette.
    #[must_use]
    pub(crate) const fn a11y_light() -> Self {
        Self {
            dark_mode: false,
            ground: egui::Color32::from_rgb(0xf5, 0xf6, 0xfa),
            panel: egui::Color32::from_rgb(0xff, 0xff, 0xff),
            viewport: egui::Color32::from_rgb(0xe4, 0xe7, 0xf0),
            surface_hover: egui::Color32::from_rgb(0xdc, 0xe1, 0xf2),
            text: egui::Color32::from_rgb(0x0b, 0x0d, 0x14),
            text_secondary: egui::Color32::from_rgb(0x3a, 0x40, 0x55),
            text_inverse: egui::Color32::from_rgb(0xff, 0xff, 0xff),
            border_violet: egui::Color32::from_rgb(0x2d, 0x35, 0x61),
            border_subtle: egui::Color32::from_rgb(0x5c, 0x64, 0x7d),
            accent_lavender: egui::Color32::from_rgb(0x2d, 0x35, 0x61),
            // Darkened slightly from Figma Page 08 (`#B00020`, `#7A4D00`, `#8C3D00`) so every
            // small-text token achieves strict WCAG AAA (>= 7.0:1) on both `ground` and `panel`.
            accent_coral: egui::Color32::from_rgb(0xa3, 0x00, 0x1e),
            spark: egui::Color32::from_rgb(0x6f, 0x46, 0x00),
            steel: egui::Color32::from_rgb(0x00, 0x4b, 0x7c),
            status_live: egui::Color32::from_rgb(0x1b, 0x5e, 0x20),
            status_waiting: egui::Color32::from_rgb(0x82, 0x38, 0x00),
            status_error: egui::Color32::from_rgb(0xa3, 0x00, 0x1e),
            radius_frame: 0,
            radius_modal: 0,
            use_corner_brackets: false,
        }
    }

    /// Returns the balanced translucent pixel-grid overlay color (`#68728a` at `0xc8` alpha),
    /// tuned for `>= 3.0:1` WCAG non-text contrast over both white and black canvas pixels.
    #[must_use]
    pub(crate) const fn pixel_grid_color(self) -> egui::Color32 {
        let _ = self;
        egui::Color32::from_rgba_unmultiplied_const(0x68, 0x72, 0x8a, 0xc8)
    }

    /// Returns the standard `1px` hairline stroke for this palette.
    #[must_use]
    pub(crate) const fn hairline_stroke(self) -> egui::Stroke {
        egui::Stroke {
            width: HAIRLINE_WIDTH,
            color: self.border_violet,
        }
    }

    /// Returns the subtle `1px` structural border stroke for resting chrome elements.
    #[must_use]
    pub(crate) const fn subtle_stroke(self) -> egui::Stroke {
        egui::Stroke {
            width: HAIRLINE_WIDTH,
            color: self.border_subtle,
        }
    }

    /// Returns the [`egui::Frame`] used for top/bottom ground chrome bars.
    pub(crate) fn ground_panel_frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.ground)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .shadow(egui::Shadow::NONE)
    }

    /// Returns the [`egui::Frame`] used for the left tool and palette sidebar.
    pub(crate) fn side_panel_frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.panel)
            .inner_margin(egui::Margin::same(8))
            .shadow(egui::Shadow::NONE)
    }

    /// Returns the [`egui::Frame`] used for the central canvas surround viewport.
    pub(crate) fn viewport_panel_frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.viewport)
            .inner_margin(egui::Margin::same(8))
            .shadow(egui::Shadow::NONE)
    }

    /// Returns the [`egui::Frame`] used for modal dialog windows.
    pub(crate) fn modal_frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.panel)
            .stroke(self.hairline_stroke())
            .corner_radius(egui::CornerRadius::same(self.radius_modal))
            .inner_margin(egui::Margin::same(16))
            .shadow(egui::Shadow::NONE)
    }
}

/// Returns the [`ThemePalette`] corresponding to `theme`.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const fn palette_for(theme: UiTheme) -> ThemePalette {
    match theme {
        UiTheme::DawnSignalis => ThemePalette::dawn_signalis(),
        UiTheme::NocturneForge => ThemePalette::nocturne_forge(),
        UiTheme::A11yDark => ThemePalette::a11y_dark(),
        UiTheme::A11yLight => ThemePalette::a11y_light(),
    }
}

/// Returns the [`AppliedVisualState`] explicitly applied to `ctx`, or `None` if not yet applied.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn applied_visual_state(ctx: &egui::Context) -> Option<AppliedVisualState> {
    ctx.data(|data| data.get_temp::<AppliedVisualState>(egui::Id::unique(ACTIVE_VISUAL_STATE_KEY)))
}

/// Returns the active [`AccessibilityConfig`] stored in `ctx`.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn active_a11y(ctx: &egui::Context) -> AccessibilityConfig {
    applied_visual_state(ctx).map_or_default(|s| s.a11y)
}

/// Returns the [`UiTheme`] explicitly applied to `ctx`, or `None` if not yet applied.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn applied_theme(ctx: &egui::Context) -> Option<UiTheme> {
    applied_visual_state(ctx).map(|s| s.theme)
}

/// Returns the chrome [`egui::FontId`] enforcing proportional sans `>= READABLE_SANS_MIN_PT`
/// when `readable_sans` is enabled, or monospace `base_size` otherwise.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn chrome_font_id(ctx: &egui::Context, base_size: f32) -> egui::FontId {
    if active_a11y(ctx).readable_sans {
        proportional_font_id(ctx, base_size)
    } else {
        egui::FontId::monospace(base_size)
    }
}

/// Returns a proportional [`egui::FontId`] enforcing `>= READABLE_SANS_MIN_PT` when
/// `readable_sans` is enabled, while keeping proportional typography in default mode.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn proportional_font_id(ctx: &egui::Context, base_size: f32) -> egui::FontId {
    let size = if active_a11y(ctx).readable_sans {
        base_size.max(READABLE_SANS_MIN_PT)
    } else {
        base_size
    };
    egui::FontId::proportional(size)
}

/// Paints a static `2.0`-pt outer focus ring in `palette.spark` when
/// `strong_focus_and_reduced_flash` is enabled.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn paint_focus_ring(
    painter: &egui::Painter,
    rect: egui::Rect,
    palette: ThemePalette,
    a11y: AccessibilityConfig,
) {
    if a11y.strong_focus_and_reduced_flash {
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(palette.radius_frame),
            egui::Stroke::new(FOCUS_RING_WIDTH, palette.spark),
            egui::StrokeKind::Outside,
        );
    }
}

/// Returns the [`UiTheme`] last applied to `ctx`, defaulting to [`UiTheme::DawnSignalis`].
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn active_theme(ctx: &egui::Context) -> UiTheme {
    applied_theme(ctx).unwrap_or_default()
}

/// Returns the active [`ThemePalette`] stored in `ctx`.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn active_palette(ctx: &egui::Context) -> ThemePalette {
    palette_for(active_theme(ctx))
}

/// Paints crisp pixel-aligned L-reticle corner brackets on all four corners of `rect`.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn paint_corner_brackets(
    painter: &egui::Painter,
    rect: egui::Rect,
    arm: f32,
    color: egui::Color32,
) {
    let clamped_arm = arm
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let t = HAIRLINE_WIDTH.max(0.0).min(clamped_arm);
    if t <= 0.0 || clamped_arm <= 0.0 {
        return;
    }
    let horiz = egui::vec2(clamped_arm, t);
    let vert = egui::vec2(t, clamped_arm);
    // Top-left
    painter.rect_filled(
        egui::Rect::from_min_size(rect.left_top(), horiz),
        0.0,
        color,
    );
    painter.rect_filled(egui::Rect::from_min_size(rect.left_top(), vert), 0.0, color);
    // Top-right
    painter.rect_filled(
        egui::Rect::from_min_size(egui::pos2(rect.right() - clamped_arm, rect.top()), horiz),
        0.0,
        color,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(egui::pos2(rect.right() - t, rect.top()), vert),
        0.0,
        color,
    );
    // Bottom-left
    painter.rect_filled(
        egui::Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - t), horiz),
        0.0,
        color,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - clamped_arm), vert),
        0.0,
        color,
    );
    // Bottom-right
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(rect.right() - clamped_arm, rect.bottom() - t),
            horiz,
        ),
        0.0,
        color,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(rect.right() - t, rect.bottom() - clamped_arm),
            vert,
        ),
        0.0,
        color,
    );
}

/// Paints corner brackets on a modal/overlay window's layer when enabled by `palette`
/// and the window is past its invisible sizing pass (`visible == true`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn paint_window_brackets(
    ctx: &egui::Context,
    response: &egui::Response,
    visible: bool,
    palette: ThemePalette,
) {
    if visible && palette.use_corner_brackets {
        paint_corner_brackets(
            &ctx.layer_painter(response.layer_id),
            response.rect,
            8.0,
            palette.spark,
        );
    }
}

/// Paints a crisp `0px` two-tone square resize handle for high contrast over any canvas pixel.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn paint_square_handle(
    painter: &egui::Painter,
    rect: egui::Rect,
    outer: egui::Color32,
    inner: egui::Color32,
) {
    painter.rect_filled(rect, 0.0, outer);
    let core = rect.shrink(HAIRLINE_WIDTH);
    if core.is_positive() {
        painter.rect_filled(core, 0.0, inner);
    }
}

/// Base ground surface (`#202538`) used for top menu bar, status bar, and primary shell chrome.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const GROUND: egui::Color32 = egui::Color32::from_rgb(0x20, 0x25, 0x38);

/// Elevated panel surface (`#292f44`) used for sidebars, buttons, and modal windows.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const PANEL: egui::Color32 = egui::Color32::from_rgb(0x29, 0x2f, 0x44);

/// Deep nocturne viewport backdrop (`#131726`) used behind the canvas and dark-on-accent text.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const VIEWPORT: egui::Color32 = egui::Color32::from_rgb(0x13, 0x17, 0x26);

/// Primary high-contrast foreground text (`#e0e4ef`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const TEXT: egui::Color32 = egui::Color32::from_rgb(0xe0, 0xe4, 0xef);

/// Secondary muted label text (`#a6aab9`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const TEXT_SECONDARY: egui::Color32 = egui::Color32::from_rgb(0xa6, 0xaa, 0xb9);

/// Signature `1px` violet hairline border (`#9184d9`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const BORDER_VIOLET: egui::Color32 = egui::Color32::from_rgb(0x91, 0x84, 0xd9);

/// Muted slate structural divider (`#3a415c`) for resting tool tiles and chrome hairlines.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const BORDER_SUBTLE: egui::Color32 = egui::Color32::from_rgb(0x3a, 0x41, 0x5c);

/// Elevated slate fill (`#3a415c`) used to highlight hovered menu bar headers and dropdown items.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const SURFACE_HOVER: egui::Color32 = BORDER_SUBTLE;

/// Soft lavender hover and secondary accent (`#a7a1db`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const ACCENT_LAVENDER: egui::Color32 = egui::Color32::from_rgb(0xa7, 0xa1, 0xdb);

/// Active selection and primary call-to-action coral accent (`#fc6183`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const ACCENT_CORAL: egui::Color32 = egui::Color32::from_rgb(0xfc, 0x61, 0x83);

/// Warm spark gold (`#fee484`) used for uppercase sidebar section headers.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const SPARK: egui::Color32 = egui::Color32::from_rgb(0xfe, 0xe4, 0x84);

/// Steel blue (`#7cabcc`) used for informational links and secondary highlights.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const STEEL: egui::Color32 = egui::Color32::from_rgb(0x7c, 0xab, 0xcc);

/// Live/clean semantic status accent (`#e1e49e`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const STATUS_LIVE: egui::Color32 = egui::Color32::from_rgb(0xe1, 0xe4, 0x9e);

/// Waiting/modified semantic status accent (`#ffa44e`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const STATUS_WAITING: egui::Color32 = egui::Color32::from_rgb(0xff, 0xa4, 0x4e);

/// Error semantic status accent (`#ff7a73`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const STATUS_ERROR: egui::Color32 = egui::Color32::from_rgb(0xff, 0x7a, 0x73);

/// Corner radius in logical pixels for buttons, menus, and input frames (`4px`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const RADIUS_FRAME: u8 = 4;

/// Corner radius in logical pixels for modal windows (`8px`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const RADIUS_MODAL: u8 = 8;

/// Standard `1px` hairline stroke width for borders and separators.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const HAIRLINE_WIDTH: f32 = 1.0;

/// Builds [`egui::Visuals`] for the specified [`UiTheme`] and [`AccessibilityConfig`].
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn visuals_for_state(theme: UiTheme, a11y: AccessibilityConfig) -> egui::Visuals {
    let palette = palette_for(theme);
    let mut visuals = if palette.dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.dark_mode = palette.dark_mode;
    // Keep `override_text_color` unset so selected widgets can use high-contrast `text_inverse`
    // on `accent_coral` fills while standard widgets render in `text`.
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(palette.text_secondary);

    visuals.panel_fill = palette.ground;
    visuals.window_fill = palette.panel;
    visuals.faint_bg_color = palette.panel;
    visuals.extreme_bg_color = palette.viewport;
    visuals.text_edit_bg_color = Some(palette.viewport);

    visuals.window_stroke = palette.hairline_stroke();
    visuals.window_corner_radius = egui::CornerRadius::same(palette.radius_modal);
    visuals.menu_corner_radius = egui::CornerRadius::same(palette.radius_frame);
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.popup_shadow = egui::Shadow::NONE;
    visuals.text_cursor.blink = !a11y.strong_focus_and_reduced_flash;

    visuals.selection = egui::style::Selection {
        bg_fill: palette.accent_coral,
        // Keep `text_inverse` on `accent_coral` so selected text remains WCAG AAA
        // (7.40:1 dark, 7.33:1 light); focused controls draw their 2pt `spark` ring
        // separately via `paint_focus_ring`.
        stroke: egui::Stroke::new(HAIRLINE_WIDTH, palette.text_inverse),
    };

    visuals.hyperlink_color = palette.steel;
    visuals.warn_fg_color = palette.status_waiting;
    visuals.error_fg_color = palette.status_error;

    let frame_radius = egui::CornerRadius::same(palette.radius_frame);
    visuals.widgets = egui::style::Widgets {
        noninteractive: egui::style::WidgetVisuals {
            weak_bg_fill: palette.ground,
            bg_fill: palette.ground,
            bg_stroke: palette.hairline_stroke(),
            fg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, palette.text),
            corner_radius: frame_radius,
            expansion: 0.0,
        },
        inactive: egui::style::WidgetVisuals {
            weak_bg_fill: palette.panel,
            bg_fill: palette.panel,
            bg_stroke: palette.hairline_stroke(),
            fg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, palette.text),
            corner_radius: frame_radius,
            expansion: 0.0,
        },
        hovered: egui::style::WidgetVisuals {
            weak_bg_fill: palette.surface_hover,
            bg_fill: palette.surface_hover,
            bg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, palette.accent_lavender),
            fg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, palette.text),
            corner_radius: frame_radius,
            expansion: 0.0,
        },
        active: egui::style::WidgetVisuals {
            weak_bg_fill: palette.ground,
            bg_fill: palette.ground,
            bg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, palette.accent_coral),
            fg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, palette.text),
            corner_radius: frame_radius,
            expansion: 0.0,
        },
        open: egui::style::WidgetVisuals {
            weak_bg_fill: palette.surface_hover,
            bg_fill: palette.ground,
            bg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, palette.accent_lavender),
            fg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, palette.text),
            corner_radius: frame_radius,
            expansion: 0.0,
        },
    };

    visuals
}

/// Applies hover fill and `accent_lavender` hover stroke for `theme` inside dropdown menus.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn menu_style_for(theme: UiTheme, style: &mut egui::Style) {
    let palette = palette_for(theme);
    egui::containers::menu::menu_style(style);
    style.visuals.panel_fill = palette.panel;
    style.visuals.window_fill = palette.panel;
    style.visuals.window_stroke = palette.hairline_stroke();
    style.visuals.menu_corner_radius = egui::CornerRadius::same(palette.radius_frame);
    style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(palette.radius_frame);
    style.visuals.widgets.hovered.weak_bg_fill = palette.surface_hover;
    style.visuals.widgets.hovered.bg_fill = palette.surface_hover;
    style.visuals.widgets.hovered.bg_stroke =
        egui::Stroke::new(HAIRLINE_WIDTH, palette.accent_lavender);
    style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(palette.radius_frame);
    style.visuals.widgets.active.bg_stroke =
        egui::Stroke::new(HAIRLINE_WIDTH, palette.accent_coral);
    style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(palette.radius_frame);
}

/// Returns the font definitions applied by [`apply_visual_state`] (default `egui` fonts without `"Hack"` fallback).
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn theme_font_definitions() -> egui::FontDefinitions {
    egui::FontDefinitions::default()
}

/// Applies `state` (theme + accessibility overrides) to `ctx` with zero motion
/// and [`theme_font_definitions`] (no `"Hack"` fallback).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn apply_visual_state(ctx: &egui::Context, state: AppliedVisualState) {
    let palette = palette_for(state.theme);
    let defaults = egui::Style::default();
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(ACTIVE_VISUAL_STATE_KEY), state));
    ctx.set_fonts(theme_font_definitions());
    ctx.set_theme(if palette.dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    ctx.all_styles_mut(|style| {
        style.visuals = visuals_for_state(state.theme, state.a11y);
        style.animation_time = 0.0;
        style.scroll_animation = egui::style::ScrollAnimation::none();
        if state.a11y.readable_sans {
            style.text_styles.insert(
                egui::TextStyle::Small,
                egui::FontId::proportional(READABLE_SANS_MIN_PT),
            );
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
            style
                .text_styles
                .insert(egui::TextStyle::Monospace, egui::FontId::monospace(13.0));
            style
                .text_styles
                .insert(egui::TextStyle::Heading, egui::FontId::proportional(18.0));
        } else {
            style.text_styles.clone_from(&defaults.text_styles);
        }
        style.spacing.interact_size = if state.a11y.large_targets {
            egui::vec2(40.0, LARGE_TARGET_MIN)
        } else {
            defaults.spacing.interact_size
        };
    });
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use super::{
        ACCENT_CORAL, ACCENT_LAVENDER, AppliedVisualState, BORDER_SUBTLE, BORDER_VIOLET, GROUND,
        HAIRLINE_WIDTH, PANEL, RADIUS_FRAME, RADIUS_MODAL, SPARK, STATUS_ERROR, STATUS_LIVE,
        STATUS_WAITING, STEEL, SURFACE_HOVER, TEXT, TEXT_SECONDARY, ThemePalette, VIEWPORT,
        apply_visual_state, menu_style_for, theme_font_definitions, visuals_for_state,
    };
    use crate::preferences::{AccessibilityConfig, UiTheme};

    fn apply_theme(ctx: &egui::Context, theme: UiTheme) {
        apply_visual_state(
            ctx,
            AppliedVisualState {
                theme,
                a11y: AccessibilityConfig::default(),
            },
        );
    }

    fn visuals_for(theme: UiTheme) -> egui::Visuals {
        visuals_for_state(theme, AccessibilityConfig::default())
    }

    fn relative_luminance(color: egui::Color32) -> f64 {
        let channel = |byte: u8| -> f64 {
            let s = f64::from(byte) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.0722_f64.mul_add(
            channel(color.b()),
            0.2126_f64.mul_add(channel(color.r()), 0.7152 * channel(color.g())),
        )
    }

    fn contrast_ratio(a: egui::Color32, b: egui::Color32) -> f64 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    fn composite_over(fg: egui::Color32, bg: egui::Color32) -> egui::Color32 {
        let inv = 1.0 - f64::from(fg.a()) / 255.0;
        let mix = |p: u8, b: u8| -> u8 {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "composited RGBA channel stays within 0..=255"
            )]
            let out = f64::from(p)
                .mul_add(1.0, f64::from(b) * inv)
                .round()
                .clamp(0.0, 255.0) as u8;
            out
        };
        egui::Color32::from_rgb(
            mix(fg.r(), bg.r()),
            mix(fg.g(), bg.g()),
            mix(fg.b(), bg.b()),
        )
    }

    #[test]
    fn pixel_grid_color_meets_non_text_contrast_on_white_and_black() {
        let palettes = [
            ("nocturne_forge", ThemePalette::nocturne_forge()),
            ("dawn_signalis", ThemePalette::dawn_signalis()),
            ("a11y_dark", ThemePalette::a11y_dark()),
            ("a11y_light", ThemePalette::a11y_light()),
        ];
        for (name, palette) in palettes {
            let grid = palette.pixel_grid_color();
            let over_white = composite_over(grid, egui::Color32::WHITE);
            let over_black = composite_over(grid, egui::Color32::BLACK);
            let cr_white = contrast_ratio(over_white, egui::Color32::WHITE);
            let cr_black = contrast_ratio(over_black, egui::Color32::BLACK);
            assert!(
                cr_white >= 3.0,
                "{name} pixel grid contrast on white is {cr_white:.3} (< 3.0)"
            );
            assert!(
                cr_black >= 3.0,
                "{name} pixel grid contrast on black is {cr_black:.3} (< 3.0)"
            );
        }
    }

    #[test]
    fn nocturne_forge_palette_tokens_match_spec() {
        let nf = ThemePalette::nocturne_forge();
        assert_eq!(GROUND, egui::Color32::from_rgb(0x20, 0x25, 0x38));
        assert_eq!(PANEL, egui::Color32::from_rgb(0x29, 0x2f, 0x44));
        assert_eq!(VIEWPORT, egui::Color32::from_rgb(0x13, 0x17, 0x26));
        assert_eq!(TEXT, egui::Color32::from_rgb(0xe0, 0xe4, 0xef));
        assert_eq!(TEXT_SECONDARY, egui::Color32::from_rgb(0xa6, 0xaa, 0xb9));
        assert_eq!(BORDER_VIOLET, egui::Color32::from_rgb(0x91, 0x84, 0xd9));
        assert_eq!(BORDER_SUBTLE, egui::Color32::from_rgb(0x3a, 0x41, 0x5c));
        assert_eq!(
            nf.subtle_stroke(),
            egui::Stroke::new(HAIRLINE_WIDTH, BORDER_SUBTLE)
        );
        assert_eq!(ACCENT_LAVENDER, egui::Color32::from_rgb(0xa7, 0xa1, 0xdb));
        assert_eq!(ACCENT_CORAL, egui::Color32::from_rgb(0xfc, 0x61, 0x83));
        assert_eq!(SPARK, egui::Color32::from_rgb(0xfe, 0xe4, 0x84));
        assert_eq!(STEEL, egui::Color32::from_rgb(0x7c, 0xab, 0xcc));
        assert_eq!(STATUS_LIVE, egui::Color32::from_rgb(0xe1, 0xe4, 0x9e));
        assert_eq!(STATUS_WAITING, egui::Color32::from_rgb(0xff, 0xa4, 0x4e));
        assert_eq!(STATUS_ERROR, egui::Color32::from_rgb(0xff, 0x7a, 0x73));
        let expected_grid = egui::Color32::from_rgba_unmultiplied(0x68, 0x72, 0x8a, 0xc8);
        assert_eq!(nf.pixel_grid_color(), expected_grid);
        let ds = ThemePalette::dawn_signalis();
        assert_eq!(ds.pixel_grid_color(), expected_grid);
        assert_eq!(ThemePalette::a11y_dark().pixel_grid_color(), expected_grid);
        assert_eq!(ThemePalette::a11y_light().pixel_grid_color(), expected_grid);

        assert_eq!(RADIUS_FRAME, 4);
        assert_eq!(RADIUS_MODAL, 8);
        assert!((HAIRLINE_WIDTH - 1.0).abs() < f32::EPSILON);
        assert_eq!(
            nf.hairline_stroke(),
            egui::Stroke::new(HAIRLINE_WIDTH, BORDER_VIOLET)
        );
    }

    #[test]
    fn forge_visuals_match_nocturne_tokens() {
        let nf = ThemePalette::nocturne_forge();
        let visuals = visuals_for(UiTheme::NocturneForge);
        assert!(visuals.dark_mode);
        assert_eq!(visuals.panel_fill, GROUND);
        assert_eq!(visuals.window_fill, PANEL);
        assert_eq!(visuals.faint_bg_color, PANEL);
        assert_eq!(visuals.extreme_bg_color, VIEWPORT);
        assert_eq!(visuals.text_edit_bg_color, Some(VIEWPORT));
        assert_eq!(visuals.text_color(), TEXT);
        assert_eq!(visuals.weak_text_color, Some(TEXT_SECONDARY));
        assert_eq!(visuals.hyperlink_color, STEEL);
        assert_eq!(visuals.warn_fg_color, STATUS_WAITING);
        assert_eq!(visuals.error_fg_color, STATUS_ERROR);

        assert_eq!(visuals.window_stroke, nf.hairline_stroke());
        assert_eq!(
            visuals.window_corner_radius,
            egui::CornerRadius::same(RADIUS_MODAL)
        );
        assert_eq!(
            visuals.menu_corner_radius,
            egui::CornerRadius::same(RADIUS_FRAME)
        );
        assert_eq!(visuals.window_shadow, egui::Shadow::NONE);
        assert_eq!(visuals.popup_shadow, egui::Shadow::NONE);

        assert_eq!(visuals.selection.bg_fill, ACCENT_CORAL);
        assert_eq!(
            visuals.selection.stroke,
            egui::Stroke::new(HAIRLINE_WIDTH, VIEWPORT)
        );

        let frame_radius = egui::CornerRadius::same(RADIUS_FRAME);
        for widget in [
            &visuals.widgets.noninteractive,
            &visuals.widgets.inactive,
            &visuals.widgets.hovered,
            &visuals.widgets.active,
            &visuals.widgets.open,
        ] {
            assert_eq!(widget.corner_radius, frame_radius);
            assert_eq!(widget.fg_stroke.color, TEXT);
        }
    }

    #[test]
    fn panel_and_modal_frames_have_no_shadows_and_exact_radii() {
        let nf = ThemePalette::nocturne_forge();
        assert_eq!(nf.ground_panel_frame().fill, GROUND);
        assert_eq!(nf.ground_panel_frame().shadow, egui::Shadow::NONE);
        assert_eq!(nf.side_panel_frame().fill, PANEL);
        assert_eq!(nf.side_panel_frame().shadow, egui::Shadow::NONE);
        assert_eq!(nf.viewport_panel_frame().fill, VIEWPORT);
        assert_eq!(nf.viewport_panel_frame().shadow, egui::Shadow::NONE);

        let modal = nf.modal_frame();
        assert_eq!(modal.fill, PANEL);
        assert_eq!(modal.stroke, nf.hairline_stroke());
        assert_eq!(modal.corner_radius, egui::CornerRadius::same(RADIUS_MODAL));
        assert_eq!(modal.shadow, egui::Shadow::NONE);
    }

    #[test]
    fn apply_forge_theme_configures_context_without_animation() {
        let ctx = egui::Context::default();
        apply_theme(&ctx, UiTheme::NocturneForge);

        let style = ctx.global_style();
        assert!(style.visuals.dark_mode);
        assert_eq!(style.visuals.panel_fill, GROUND);
        assert_eq!(style.visuals.window_fill, PANEL);
        assert_eq!(style.visuals.extreme_bg_color, VIEWPORT);
        assert_eq!(style.visuals.selection.bg_fill, ACCENT_CORAL);
        assert_eq!(style.visuals.window_shadow, egui::Shadow::NONE);
        assert_eq!(style.visuals.popup_shadow, egui::Shadow::NONE);
        assert_eq!(
            style.visuals.window_corner_radius,
            egui::CornerRadius::same(RADIUS_MODAL)
        );
        assert_eq!(
            style.visuals.menu_corner_radius,
            egui::CornerRadius::same(RADIUS_FRAME)
        );
        assert!(style.animation_time.abs() < f32::EPSILON);
    }

    #[test]
    fn hovered_and_open_menu_visuals_contrast_with_ground_and_panel() {
        assert_eq!(SURFACE_HOVER, BORDER_SUBTLE);
        assert_ne!(SURFACE_HOVER, GROUND);
        assert_ne!(SURFACE_HOVER, PANEL);

        let visuals = visuals_for(UiTheme::NocturneForge);
        assert_eq!(visuals.widgets.hovered.weak_bg_fill, SURFACE_HOVER);
        assert_eq!(visuals.widgets.hovered.bg_fill, SURFACE_HOVER);
        assert_eq!(visuals.widgets.hovered.bg_stroke.color, ACCENT_LAVENDER);
        assert_eq!(visuals.widgets.hovered.fg_stroke.color, TEXT);

        assert_eq!(visuals.widgets.open.weak_bg_fill, SURFACE_HOVER);
        assert_eq!(visuals.widgets.open.bg_fill, GROUND);
        assert_eq!(visuals.widgets.open.bg_stroke.color, ACCENT_LAVENDER);

        let mut menu_style = egui::Style {
            visuals: visuals_for(UiTheme::NocturneForge),
            ..Default::default()
        };
        menu_style_for(UiTheme::NocturneForge, &mut menu_style);
        assert_eq!(
            menu_style.visuals.widgets.hovered.weak_bg_fill,
            SURFACE_HOVER
        );
        assert_eq!(menu_style.visuals.widgets.hovered.bg_fill, SURFACE_HOVER);
        assert_eq!(
            menu_style.visuals.widgets.hovered.bg_stroke.color,
            ACCENT_LAVENDER
        );
        assert_eq!(
            menu_style.visuals.widgets.active.bg_stroke.color,
            ACCENT_CORAL
        );
    }

    #[test]
    fn dawn_signalis_palette_matches_v1_1_wcag_aa_tokens() {
        use super::{ThemePalette, active_palette, active_theme};
        use crate::preferences::UiTheme;

        let ds = ThemePalette::dawn_signalis();
        let rgb = egui::Color32::from_rgb;
        assert_eq!(ds.ground, rgb(0x16, 0x19, 0x25));
        assert_eq!(ds.panel, rgb(0x1f, 0x24, 0x36));
        assert_eq!(ds.viewport, rgb(0x0d, 0x10, 0x1a));
        assert_eq!(ds.surface_hover, rgb(0x2c, 0x32, 0x4b));
        assert_eq!(ds.text, rgb(0xe8, 0xec, 0xf5));
        assert_eq!(ds.text_secondary, rgb(0x9e, 0xa6, 0xbe));
        assert_eq!(ds.border_violet, rgb(0x68, 0x72, 0x96));
        assert_eq!(ds.border_subtle, rgb(0x32, 0x39, 0x52));
        assert_eq!(ds.accent_lavender, rgb(0xa7, 0xa1, 0xdb));
        assert_eq!(ds.accent_coral, rgb(0xfc, 0x61, 0x83));
        assert_eq!(ds.spark, rgb(0xfe, 0xe4, 0x84));
        assert_eq!(ds.steel, rgb(0x7c, 0xab, 0xcc));
        assert_eq!(ds.status_live, rgb(0xe1, 0xe4, 0x9e));
        assert_eq!(ds.status_waiting, rgb(0xff, 0xa4, 0x4e));
        assert_eq!(ds.status_error, rgb(0xff, 0x66, 0x7a));
        assert_eq!((ds.radius_frame, ds.radius_modal), (0, 0));
        assert!(ds.use_corner_brackets);
        assert!(!ThemePalette::nocturne_forge().use_corner_brackets);

        let ctx = egui::Context::default();
        apply_theme(&ctx, UiTheme::DawnSignalis);
        assert_eq!(active_theme(&ctx), UiTheme::DawnSignalis);
        assert_eq!(active_palette(&ctx), ds);
        let style = ctx.global_style();
        assert_eq!(style.visuals.panel_fill, ds.ground);
        assert_eq!(style.visuals.window_corner_radius, egui::CornerRadius::ZERO);
        assert_eq!(style.visuals.menu_corner_radius, egui::CornerRadius::ZERO);
        assert_eq!(style.visuals.error_fg_color, ds.status_error);
    }

    #[test]
    fn paint_corner_brackets_and_square_handle_emit_sharp_rects() {
        use super::{ThemePalette, paint_corner_brackets, paint_square_handle};

        let ds = ThemePalette::dawn_signalis();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(40.0, 40.0));
            paint_corner_brackets(ui.painter(), rect, 6.0, ds.spark);
            let tiny = egui::Rect::from_min_size(egui::pos2(60.0, 10.0), egui::vec2(4.0, 4.0));
            paint_corner_brackets(ui.painter(), tiny, 10.0, ds.spark);
            paint_square_handle(
                ui.painter(),
                egui::Rect::from_min_size(egui::pos2(80.0, 10.0), egui::vec2(7.0, 7.0)),
                ds.border_violet,
                ds.viewport,
            );
        });
        out.textures_delta.clear();
        let bracket_rects = out
            .shapes
            .iter()
            .filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == ds.spark))
            .count();
        assert_eq!(bracket_rects, 16);
        let handle_outer = out.shapes.iter().any(|c| {
            matches!(
                &c.shape,
                egui::Shape::Rect(r)
                    if r.fill == ds.border_violet && r.corner_radius == egui::CornerRadius::ZERO
            )
        });
        assert!(handle_outer);
    }

    #[test]
    fn apply_theme_does_not_push_hack_font_fallback() {
        for theme in [UiTheme::DawnSignalis, UiTheme::NocturneForge] {
            let ctx = egui::Context::default();
            apply_theme(&ctx, theme);
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.label("modified");
            });
            out.textures_delta.clear();
            let fonts = theme_font_definitions();
            let proportional = fonts.families.get(&egui::FontFamily::Proportional).unwrap();
            assert!(!proportional.iter().any(|name| name == "Hack"));
            let monospace = fonts.families.get(&egui::FontFamily::Monospace).unwrap();
            assert_ne!(monospace, &[] as &[String]);
        }
    }

    #[test]
    fn a11y_dark_and_light_tokens_satisfy_wcag_aaa_contrast() {
        let dark = ThemePalette::a11y_dark();
        assert!(dark.dark_mode);
        assert_eq!((dark.radius_frame, dark.radius_modal), (0, 0));
        assert!(!dark.use_corner_brackets);
        for fg in [
            dark.text,
            dark.text_secondary,
            dark.spark,
            dark.steel,
            dark.status_live,
            dark.status_waiting,
            dark.status_error,
        ] {
            assert!(
                contrast_ratio(fg, dark.panel) >= 7.22,
                "A11yDark fg {fg:?} on panel failed AAA: {}",
                contrast_ratio(fg, dark.panel)
            );
            assert!(
                contrast_ratio(fg, dark.ground) >= 7.76,
                "A11yDark fg {fg:?} on ground failed AAA: {}",
                contrast_ratio(fg, dark.ground)
            );
        }
        assert!(contrast_ratio(dark.border_subtle, dark.panel) >= 4.67);
        assert!(contrast_ratio(dark.border_violet, dark.panel) >= 8.09);
        assert!(contrast_ratio(dark.text_inverse, dark.accent_coral) >= 7.39);
        assert!(contrast_ratio(dark.text_inverse, dark.accent_lavender) >= 11.76);

        let light = ThemePalette::a11y_light();
        assert!(!light.dark_mode);
        assert_eq!((light.radius_frame, light.radius_modal), (0, 0));
        assert!(!light.use_corner_brackets);
        for fg in [
            light.text,
            light.text_secondary,
            light.spark,
            light.steel,
            light.status_live,
            light.status_waiting,
            light.status_error,
            light.accent_coral,
            light.accent_lavender,
        ] {
            assert!(
                contrast_ratio(fg, light.panel) >= 7.86,
                "A11yLight fg {fg:?} on panel failed AAA: {}",
                contrast_ratio(fg, light.panel)
            );
            assert!(
                contrast_ratio(fg, light.ground) >= 7.28,
                "A11yLight fg {fg:?} on ground failed AAA: {}",
                contrast_ratio(fg, light.ground)
            );
        }
        assert!(contrast_ratio(light.border_subtle, light.panel) >= 5.87);
        assert!(contrast_ratio(light.border_subtle, light.ground) >= 5.44);
        assert!(contrast_ratio(light.border_subtle, light.viewport) >= 4.75);
        assert!(contrast_ratio(light.border_violet, light.panel) >= 11.70);
        assert!(contrast_ratio(light.text_inverse, light.accent_coral) >= 8.15);
        assert!(contrast_ratio(light.text_inverse, light.accent_lavender) >= 11.70);
    }

    #[test]
    fn apply_visual_state_enforces_sans_floor_large_targets_and_no_blink() {
        use super::{
            AppliedVisualState, HAIRLINE_WIDTH, LARGE_TARGET_MIN, READABLE_SANS_MIN_PT,
            active_a11y, apply_visual_state, chrome_font_id,
        };
        use crate::preferences::AccessibilityConfig;

        let ctx = egui::Context::default();
        let a11y = AccessibilityConfig {
            readable_sans: true,
            large_targets: true,
            strong_focus_and_reduced_flash: true,
        };
        for (theme, expected_dark) in [(UiTheme::A11yDark, true), (UiTheme::A11yLight, false)] {
            apply_visual_state(&ctx, AppliedVisualState { theme, a11y });
            let style = ctx.global_style();
            assert_eq!(style.visuals.dark_mode, expected_dark);
            assert!((style.visuals.selection.stroke.width - HAIRLINE_WIDTH).abs() < f32::EPSILON);
            assert!(
                contrast_ratio(
                    style.visuals.selection.stroke.color,
                    style.visuals.selection.bg_fill,
                ) >= 7.0,
                "selection stroke on bg_fill must stay WCAG AAA in {theme:?}"
            );
        }
        assert_eq!(active_a11y(&ctx), a11y);
        assert_eq!(ctx.theme(), egui::Theme::Light);

        let style = ctx.global_style();
        assert!(!style.visuals.dark_mode);
        assert!(!style.visuals.text_cursor.blink);
        assert_eq!(
            style.visuals.selection.stroke.color,
            ThemePalette::a11y_light().text_inverse
        );
        assert!(style.spacing.interact_size.y >= LARGE_TARGET_MIN);
        for text_style in [
            egui::TextStyle::Small,
            egui::TextStyle::Body,
            egui::TextStyle::Button,
            egui::TextStyle::Heading,
        ] {
            let font = style.text_styles.get(&text_style).expect("text style set");
            assert_eq!(font.family, egui::FontFamily::Proportional);
            assert!(font.size >= READABLE_SANS_MIN_PT);
        }
        let chrome_font = chrome_font_id(&ctx, 9.5);
        assert_eq!(chrome_font.family, egui::FontFamily::Proportional);
        assert!((chrome_font.size - READABLE_SANS_MIN_PT).abs() < f32::EPSILON);

        // Switching back to default restores monospace chrome font and cursor blink.
        apply_visual_state(
            &ctx,
            AppliedVisualState {
                theme: UiTheme::DawnSignalis,
                a11y: AccessibilityConfig::default(),
            },
        );
        assert_eq!(ctx.theme(), egui::Theme::Dark);
        assert!(ctx.global_style().visuals.text_cursor.blink);
        let default_font = chrome_font_id(&ctx, 9.5);
        assert_eq!(default_font.family, egui::FontFamily::Monospace);
        assert!((default_font.size - 9.5).abs() < f32::EPSILON);
    }

    #[test]
    fn paint_focus_ring_draws_static_2pt_outside_stroke_when_enabled() {
        use super::{FOCUS_RING_WIDTH, ThemePalette, paint_focus_ring};
        use crate::preferences::AccessibilityConfig;

        let palette = ThemePalette::a11y_dark();
        let rect = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(40.0, 28.0));
        let ctx = egui::Context::default();
        let mut out_off = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_focus_ring(ui.painter(), rect, palette, AccessibilityConfig::default());
        });
        out_off.textures_delta.clear();
        assert_eq!(out_off.shapes, [] as [eframe::epaint::ClippedShape; 0]);

        let on = AccessibilityConfig {
            strong_focus_and_reduced_flash: true,
            ..AccessibilityConfig::default()
        };
        let mut out_on = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_focus_ring(ui.painter(), rect, palette, on);
        });
        out_on.textures_delta.clear();
        let ring = out_on.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.stroke.color == palette.spark => Some(r),
            _ => None,
        });
        let ring = ring.expect("focus ring rect emitted");
        assert!((ring.stroke.width - FOCUS_RING_WIDTH).abs() < f32::EPSILON);
        assert_eq!(ring.stroke_kind, egui::StrokeKind::Outside);
    }
}
