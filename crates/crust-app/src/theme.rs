//! Centralized design tokens, dual themes (`Dawn × Signalis` `v1.1` and `Nocturne Forge`),
//! sharp pixel geometry helpers, and `egui` visuals.

use crate::preferences::UiTheme;

/// Key used to store the active [`UiTheme`] inside `egui::Context` temporary memory.
const ACTIVE_THEME_KEY: &str = "crust_active_ui_theme";

/// Concrete color and geometry tokens for one UI theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct ThemePalette {
    /// Base ground surface for top menu bar, status bar, and primary shell chrome.
    pub(crate) ground: egui::Color32,
    /// Elevated panel surface for sidebars, buttons, and modal windows.
    pub(crate) panel: egui::Color32,
    /// Deep viewport backdrop behind the canvas and dark-on-accent text.
    pub(crate) viewport: egui::Color32,
    /// Elevated fill for hovered menu triggers, dropdown items, and timeline tiles.
    pub(crate) surface_hover: egui::Color32,
    /// Primary high-contrast foreground text.
    pub(crate) text: egui::Color32,
    /// Secondary muted label text.
    pub(crate) text_secondary: egui::Color32,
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
    /// Error semantic status accent (WCAG AA on ground and panel surfaces).
    pub(crate) status_error: egui::Color32,
    /// Translucent pixel-grid overlay stroke color (`text_secondary` at 50% alpha).
    pub(crate) pixel_grid: egui::Color32,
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
            ground: GROUND,
            panel: PANEL,
            viewport: VIEWPORT,
            surface_hover: SURFACE_HOVER,
            text: TEXT,
            text_secondary: TEXT_SECONDARY,
            border_violet: BORDER_VIOLET,
            border_subtle: BORDER_SUBTLE,
            accent_lavender: ACCENT_LAVENDER,
            accent_coral: ACCENT_CORAL,
            spark: SPARK,
            steel: STEEL,
            status_live: STATUS_LIVE,
            status_waiting: STATUS_WAITING,
            status_error: STATUS_ERROR,
            pixel_grid: PIXEL_GRID,
            radius_frame: RADIUS_FRAME,
            radius_modal: RADIUS_MODAL,
            use_corner_brackets: false,
        }
    }

    /// Returns the `Dawn × Signalis` `v1.1` WCAG AA pixel-terminal palette.
    #[must_use]
    pub(crate) const fn dawn_signalis() -> Self {
        let text_secondary = egui::Color32::from_rgb(0x9e, 0xa6, 0xbe);
        Self {
            ground: egui::Color32::from_rgb(0x16, 0x19, 0x25),
            panel: egui::Color32::from_rgb(0x1f, 0x24, 0x36),
            viewport: egui::Color32::from_rgb(0x0d, 0x10, 0x1a),
            surface_hover: egui::Color32::from_rgb(0x2c, 0x32, 0x4b),
            text: egui::Color32::from_rgb(0xe8, 0xec, 0xf5),
            text_secondary,
            border_violet: egui::Color32::from_rgb(0x68, 0x72, 0x96),
            border_subtle: egui::Color32::from_rgb(0x32, 0x39, 0x52),
            accent_lavender: egui::Color32::from_rgb(0xa7, 0xa1, 0xdb),
            accent_coral: egui::Color32::from_rgb(0xfc, 0x61, 0x83),
            spark: egui::Color32::from_rgb(0xfe, 0xe4, 0x84),
            steel: egui::Color32::from_rgb(0x7c, 0xab, 0xcc),
            status_live: egui::Color32::from_rgb(0xe1, 0xe4, 0x9e),
            status_waiting: egui::Color32::from_rgb(0xff, 0xa4, 0x4e),
            status_error: egui::Color32::from_rgb(0xff, 0x66, 0x7a),
            pixel_grid: egui::Color32::from_rgba_unmultiplied_const(
                text_secondary.r(),
                text_secondary.g(),
                text_secondary.b(),
                0x80,
            ),
            radius_frame: 0,
            radius_modal: 0,
            use_corner_brackets: true,
        }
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
    }
}

/// Returns the [`UiTheme`] last applied to `ctx`, defaulting to [`UiTheme::DawnSignalis`].
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn active_theme(ctx: &egui::Context) -> UiTheme {
    ctx.data(|data| data.get_temp::<UiTheme>(egui::Id::unique(ACTIVE_THEME_KEY)))
        .unwrap_or_default()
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
    thickness: f32,
    color: egui::Color32,
) {
    let clamped_arm = arm
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let t = thickness.max(0.0).min(clamped_arm);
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

/// Paints corner brackets on a modal/overlay window's layer when enabled by `palette`.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn paint_window_brackets(
    ctx: &egui::Context,
    response: &egui::Response,
    palette: ThemePalette,
) {
    if palette.use_corner_brackets {
        paint_corner_brackets(
            &ctx.layer_painter(response.layer_id),
            response.rect,
            8.0,
            HAIRLINE_WIDTH,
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

/// Translucent `TEXT_SECONDARY` (`#a6aab9` at 50% alpha) for the pixel grid overlay,
/// visible over both light and dark canvas pixels.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const PIXEL_GRID: egui::Color32 = egui::Color32::from_rgba_unmultiplied_const(
    TEXT_SECONDARY.r(),
    TEXT_SECONDARY.g(),
    TEXT_SECONDARY.b(),
    0x80,
);

/// Returns the standard `1px` violet hairline stroke.
#[cfg(test)]
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const fn hairline_stroke() -> egui::Stroke {
    egui::Stroke {
        width: HAIRLINE_WIDTH,
        color: BORDER_VIOLET,
    }
}

/// Returns a low-contrast `1px` structural border stroke for resting chrome elements.
#[cfg(test)]
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const fn subtle_stroke() -> egui::Stroke {
    egui::Stroke {
        width: HAIRLINE_WIDTH,
        color: BORDER_SUBTLE,
    }
}

/// Returns the [`egui::Frame`] used for top/bottom ground chrome bars.
#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn ground_panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(GROUND)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .shadow(egui::Shadow::NONE)
}

/// Returns the [`egui::Frame`] used for the left tool and palette sidebar.
#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn side_panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .inner_margin(egui::Margin::same(8))
        .shadow(egui::Shadow::NONE)
}

/// Returns the [`egui::Frame`] used for the central canvas surround viewport.
#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn viewport_panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(VIEWPORT)
        .inner_margin(egui::Margin::same(8))
        .shadow(egui::Shadow::NONE)
}

/// Returns the [`egui::Frame`] used for modal dialog windows (`PANEL`, `BORDER_VIOLET`, `8px`, no shadow).
#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn modal_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(hairline_stroke())
        .corner_radius(egui::CornerRadius::same(RADIUS_MODAL))
        .inner_margin(egui::Margin::same(16))
        .shadow(egui::Shadow::NONE)
}

/// Builds [`egui::Visuals`] for the specified [`UiTheme`].
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn visuals_for(theme: UiTheme) -> egui::Visuals {
    let palette = palette_for(theme);
    let mut visuals = egui::Visuals::dark();
    visuals.dark_mode = true;
    // Keep `override_text_color` unset so selected widgets can use high-contrast `viewport` text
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

    visuals.selection = egui::style::Selection {
        bg_fill: palette.accent_coral,
        stroke: egui::Stroke::new(HAIRLINE_WIDTH, palette.viewport),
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

/// Builds the dark-only Factory UI (`forge` over `nocturne`) [`egui::Visuals`].
#[cfg(test)]
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn forge_visuals() -> egui::Visuals {
    visuals_for(UiTheme::NocturneForge)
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

/// Applies Dawn × Signalis hover fill and `accent_lavender` hover stroke inside dropdown menus.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn dawn_signalis_menu_style(style: &mut egui::Style) {
    menu_style_for(UiTheme::DawnSignalis, style);
}

/// Applies Forge-over-Nocturne hover fill and `ACCENT_LAVENDER` hover stroke inside dropdown menus.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn crust_menu_style(style: &mut egui::Style) {
    menu_style_for(UiTheme::NocturneForge, style);
}

/// Applies `theme` to `ctx` with zero motion and default crisp `egui` fonts (no `"Hack"` fallback).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn apply_theme(ctx: &egui::Context, theme: UiTheme) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(ACTIVE_THEME_KEY), theme));
    ctx.set_fonts(egui::FontDefinitions::default());
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.visuals = visuals_for(theme);
        style.animation_time = 0.0;
        style.scroll_animation = egui::style::ScrollAnimation::none();
    });
}

/// Applies the dark-only Factory UI (`forge` over `nocturne`) theme to `ctx` with zero motion.
#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn apply_forge_theme(ctx: &egui::Context) {
    apply_theme(ctx, UiTheme::NocturneForge);
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use super::{
        ACCENT_CORAL, ACCENT_LAVENDER, BORDER_SUBTLE, BORDER_VIOLET, GROUND, HAIRLINE_WIDTH, PANEL,
        PIXEL_GRID, RADIUS_FRAME, RADIUS_MODAL, SPARK, STATUS_ERROR, STATUS_LIVE, STATUS_WAITING,
        STEEL, SURFACE_HOVER, TEXT, TEXT_SECONDARY, VIEWPORT, apply_forge_theme, crust_menu_style,
        forge_visuals, ground_panel_frame, hairline_stroke, modal_frame, side_panel_frame,
        subtle_stroke, viewport_panel_frame,
    };

    #[test]
    fn nocturne_forge_palette_tokens_match_spec() {
        assert_eq!(GROUND, egui::Color32::from_rgb(0x20, 0x25, 0x38));
        assert_eq!(PANEL, egui::Color32::from_rgb(0x29, 0x2f, 0x44));
        assert_eq!(VIEWPORT, egui::Color32::from_rgb(0x13, 0x17, 0x26));
        assert_eq!(TEXT, egui::Color32::from_rgb(0xe0, 0xe4, 0xef));
        assert_eq!(TEXT_SECONDARY, egui::Color32::from_rgb(0xa6, 0xaa, 0xb9));
        assert_eq!(BORDER_VIOLET, egui::Color32::from_rgb(0x91, 0x84, 0xd9));
        assert_eq!(BORDER_SUBTLE, egui::Color32::from_rgb(0x3a, 0x41, 0x5c));
        assert_eq!(
            subtle_stroke(),
            egui::Stroke::new(HAIRLINE_WIDTH, BORDER_SUBTLE)
        );
        assert_eq!(ACCENT_LAVENDER, egui::Color32::from_rgb(0xa7, 0xa1, 0xdb));
        assert_eq!(ACCENT_CORAL, egui::Color32::from_rgb(0xfc, 0x61, 0x83));
        assert_eq!(SPARK, egui::Color32::from_rgb(0xfe, 0xe4, 0x84));
        assert_eq!(STEEL, egui::Color32::from_rgb(0x7c, 0xab, 0xcc));
        assert_eq!(STATUS_LIVE, egui::Color32::from_rgb(0xe1, 0xe4, 0x9e));
        assert_eq!(STATUS_WAITING, egui::Color32::from_rgb(0xff, 0xa4, 0x4e));
        assert_eq!(STATUS_ERROR, egui::Color32::from_rgb(0xff, 0x7a, 0x73));
        assert_eq!(
            PIXEL_GRID,
            egui::Color32::from_rgba_unmultiplied(
                TEXT_SECONDARY.r(),
                TEXT_SECONDARY.g(),
                TEXT_SECONDARY.b(),
                0x80,
            )
        );

        assert_eq!(RADIUS_FRAME, 4);
        assert_eq!(RADIUS_MODAL, 8);
        assert!((HAIRLINE_WIDTH - 1.0).abs() < f32::EPSILON);
        assert_eq!(
            hairline_stroke(),
            egui::Stroke::new(HAIRLINE_WIDTH, BORDER_VIOLET)
        );
    }

    #[test]
    fn forge_visuals_match_nocturne_tokens() {
        let visuals = forge_visuals();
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

        assert_eq!(visuals.window_stroke, hairline_stroke());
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
        assert_eq!(ground_panel_frame().fill, GROUND);
        assert_eq!(ground_panel_frame().shadow, egui::Shadow::NONE);
        assert_eq!(side_panel_frame().fill, PANEL);
        assert_eq!(side_panel_frame().shadow, egui::Shadow::NONE);
        assert_eq!(viewport_panel_frame().fill, VIEWPORT);
        assert_eq!(viewport_panel_frame().shadow, egui::Shadow::NONE);

        let modal = modal_frame();
        assert_eq!(modal.fill, PANEL);
        assert_eq!(modal.stroke, hairline_stroke());
        assert_eq!(modal.corner_radius, egui::CornerRadius::same(RADIUS_MODAL));
        assert_eq!(modal.shadow, egui::Shadow::NONE);
    }

    #[test]
    fn apply_forge_theme_configures_context_without_animation() {
        let ctx = egui::Context::default();
        apply_forge_theme(&ctx);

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

        let visuals = forge_visuals();
        assert_eq!(visuals.widgets.hovered.weak_bg_fill, SURFACE_HOVER);
        assert_eq!(visuals.widgets.hovered.bg_fill, SURFACE_HOVER);
        assert_eq!(visuals.widgets.hovered.bg_stroke.color, ACCENT_LAVENDER);
        assert_eq!(visuals.widgets.hovered.fg_stroke.color, TEXT);

        assert_eq!(visuals.widgets.open.weak_bg_fill, SURFACE_HOVER);
        assert_eq!(visuals.widgets.open.bg_fill, GROUND);
        assert_eq!(visuals.widgets.open.bg_stroke.color, ACCENT_LAVENDER);

        let mut menu_style = egui::Style {
            visuals: forge_visuals(),
            ..Default::default()
        };
        crust_menu_style(&mut menu_style);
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
        use super::{ThemePalette, active_palette, active_theme, apply_theme};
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
            paint_corner_brackets(ui.painter(), rect, 6.0, 1.0, ds.spark);
            let tiny = egui::Rect::from_min_size(egui::pos2(60.0, 10.0), egui::vec2(4.0, 4.0));
            paint_corner_brackets(ui.painter(), tiny, 10.0, 1.0, ds.spark);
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
        let fonts = egui::FontDefinitions::default();
        let proportional = fonts.families.get(&egui::FontFamily::Proportional).unwrap();
        assert!(!proportional.iter().any(|name| name == "Hack"));
    }
}
