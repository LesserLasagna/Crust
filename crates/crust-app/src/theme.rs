//! Centralized Factory UI (`forge` over `nocturne`, dark-only) design tokens and `egui` visuals.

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

/// Builds the dark-only Factory UI (`forge` over `nocturne`) [`egui::Visuals`].
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn forge_visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.dark_mode = true;
    // Keep `override_text_color` unset so selected widgets can use high-contrast `VIEWPORT` text
    // on `ACCENT_CORAL` fills while standard widgets render in `TEXT`.
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(TEXT_SECONDARY);

    visuals.panel_fill = GROUND;
    visuals.window_fill = PANEL;
    visuals.faint_bg_color = PANEL;
    visuals.extreme_bg_color = VIEWPORT;
    visuals.text_edit_bg_color = Some(VIEWPORT);

    visuals.window_stroke = hairline_stroke();
    visuals.window_corner_radius = egui::CornerRadius::same(RADIUS_MODAL);
    visuals.menu_corner_radius = egui::CornerRadius::same(RADIUS_FRAME);
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.popup_shadow = egui::Shadow::NONE;

    visuals.selection = egui::style::Selection {
        bg_fill: ACCENT_CORAL,
        stroke: egui::Stroke::new(HAIRLINE_WIDTH, VIEWPORT),
    };

    visuals.hyperlink_color = STEEL;
    visuals.warn_fg_color = STATUS_WAITING;
    visuals.error_fg_color = STATUS_ERROR;

    let frame_radius = egui::CornerRadius::same(RADIUS_FRAME);
    visuals.widgets = egui::style::Widgets {
        noninteractive: egui::style::WidgetVisuals {
            weak_bg_fill: GROUND,
            bg_fill: GROUND,
            bg_stroke: hairline_stroke(),
            fg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, TEXT),
            corner_radius: frame_radius,
            expansion: 0.0,
        },
        inactive: egui::style::WidgetVisuals {
            weak_bg_fill: PANEL,
            bg_fill: PANEL,
            bg_stroke: hairline_stroke(),
            fg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, TEXT),
            corner_radius: frame_radius,
            expansion: 0.0,
        },
        hovered: egui::style::WidgetVisuals {
            weak_bg_fill: SURFACE_HOVER,
            bg_fill: SURFACE_HOVER,
            bg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, ACCENT_LAVENDER),
            fg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, TEXT),
            corner_radius: frame_radius,
            expansion: 0.0,
        },
        active: egui::style::WidgetVisuals {
            weak_bg_fill: GROUND,
            bg_fill: GROUND,
            bg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, ACCENT_CORAL),
            fg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, TEXT),
            corner_radius: frame_radius,
            expansion: 0.0,
        },
        open: egui::style::WidgetVisuals {
            weak_bg_fill: SURFACE_HOVER,
            bg_fill: GROUND,
            bg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, ACCENT_LAVENDER),
            fg_stroke: egui::Stroke::new(HAIRLINE_WIDTH, TEXT),
            corner_radius: frame_radius,
            expansion: 0.0,
        },
    };

    visuals
}

/// Applies Forge-over-Nocturne hover fill and `ACCENT_LAVENDER` hover stroke inside dropdown menus.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn crust_menu_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.visuals.widgets.hovered.weak_bg_fill = SURFACE_HOVER;
    style.visuals.widgets.hovered.bg_fill = SURFACE_HOVER;
    style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(HAIRLINE_WIDTH, ACCENT_LAVENDER);
    style.visuals.widgets.active.bg_stroke = egui::Stroke::new(HAIRLINE_WIDTH, ACCENT_CORAL);
}

/// Applies the dark-only Factory UI (`forge` over `nocturne`) theme to `ctx` with zero motion.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn apply_forge_theme(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // The modified-state diamond is in Hack, not the proportional or emoji fonts.
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .push("Hack".to_owned());
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.visuals = forge_visuals();
        style.animation_time = 0.0;
        style.scroll_animation = egui::style::ScrollAnimation::none();
    });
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
}
