//! Headless rendering tests for WCAG AAA Accessibility Mode (`#211`).

use crust_core::{PALETTE_16, Point, Tool};
use eframe::egui;

use super::PaintApp;
use super::chrome::SIDEBAR_WIDTH;
use crate::preferences::{UiTheme, UserPreferences, WorkspaceLayout};
use crate::state::{ActiveModal, PointerButton, PreferencesStorage, SettingsSection};
use crate::theme;

fn run_frame(
    ctx: &egui::Context,
    app: &mut PaintApp,
    size: egui::Vec2,
    ppp: f32,
) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size)),
        viewports: std::iter::once((
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                native_pixels_per_point: Some(ppp),
                ..Default::default()
            },
        ))
        .collect(),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
    output.textures_delta.clear();
    output
}

fn isolated_app(ctx: &egui::Context, prefs: UserPreferences) -> PaintApp {
    let mut app = PaintApp::from_loaded_preferences(ctx, prefs);
    app.state
        .set_preferences_storage(PreferencesStorage::MemoryOnly);
    app
}

fn a11y_prefs(theme: UiTheme) -> UserPreferences {
    UserPreferences {
        theme,
        accessible_ui_mode: true,
        readable_sans_font: true,
        large_targets: true,
        strong_focus_and_reduced_flash: true,
        ..UserPreferences::default()
    }
}

fn palette_swatch_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Rect> {
    let mut rects = Vec::new();
    for clipped in shapes {
        if let egui::Shape::Rect(r) = &clipped.shape
            && (r.rect.width() - theme::LARGE_TARGET_MIN).abs() < 0.5
            && (r.rect.height() - theme::LARGE_TARGET_MIN).abs() < 0.5
            && PALETTE_16
                .iter()
                .any(|c| egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a) == r.fill)
        {
            rects.push(r.rect);
        }
    }
    rects
}

#[test]
fn a11y_dark_and_light_render_without_brackets_and_with_inverse_text() {
    for (theme, expected_dark) in [(UiTheme::A11yDark, true), (UiTheme::A11yLight, false)] {
        let ctx = egui::Context::default();
        let mut app = isolated_app(&ctx, a11y_prefs(theme));
        let out = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
        let palette = theme::palette_for(theme);
        assert_eq!(palette.dark_mode, expected_dark);
        assert!(!palette.use_corner_brackets);
        assert_eq!(ctx.global_style().visuals.dark_mode, expected_dark);
        assert!(!ctx.global_style().visuals.text_cursor.blink);
        assert_eq!(ctx.global_style().visuals.panel_fill, palette.ground);
        assert_eq!(ctx.global_style().visuals.window_fill, palette.panel);
        // Active tool tile uses `text_inverse` over `accent_coral`.
        assert!(out.shapes.iter().any(|c| {
            matches!(&c.shape, egui::Shape::Rect(r) if r.fill == palette.accent_coral)
        }));
    }
}

#[test]
fn readable_sans_enforces_proportional_12pt_floor_on_chrome_text() {
    let ctx = egui::Context::default();
    let mut app = isolated_app(&ctx, a11y_prefs(UiTheme::A11yDark));
    let out = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    let mut checked = 0usize;
    for clipped in &out.shapes {
        if let egui::Shape::Text(text) = &clipped.shape {
            for section in &text.galley.job.sections {
                assert_eq!(
                    section.format.font_id.family,
                    egui::FontFamily::Proportional,
                    "expected proportional sans for '{}'",
                    text.galley.text()
                );
                assert!(
                    section.format.font_id.size >= theme::READABLE_SANS_MIN_PT - 0.01,
                    "text '{}' fell below 12pt floor: {}",
                    text.galley.text(),
                    section.format.font_id.size
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 10, "expected chrome text sections, got {checked}");
}

#[test]
fn large_targets_fit_4x4_palette_in_sidebar_and_slim_rail_at_sub_1x_dpi() {
    for ppp in [1.0, 0.5, 0.25] {
        let ctx = egui::Context::default();
        let mut app = isolated_app(&ctx, a11y_prefs(UiTheme::A11yDark));
        let out = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), ppp);
        let swatches = palette_swatch_rects(&out.shapes);
        assert!(
            swatches.len() >= 16,
            "expected 16 large palette swatches at ppp={ppp}, got {}",
            swatches.len()
        );
        for rect in swatches.iter().take(16) {
            assert!(
                rect.right() <= SIDEBAR_WIDTH + 0.5,
                "swatch {rect:?} overflowed 176pt sidebar at ppp={ppp}"
            );
        }
        // Verify SlimRailTopStrip also renders 28x28 palette swatches without panicking.
        let mut slim = isolated_app(
            &ctx,
            UserPreferences {
                workspace_layout: WorkspaceLayout::SlimRailTopStrip,
                ..a11y_prefs(UiTheme::A11yLight)
            },
        );
        let slim_out = run_frame(&ctx, &mut slim, egui::vec2(1024.0, 768.0), ppp);
        assert!(
            palette_swatch_rects(&slim_out.shapes).len() >= 16,
            "expected 16 large swatches in SlimRailTopStrip at ppp={ppp}"
        );
    }
}

#[test]
fn reduced_flash_suppresses_history_flash_including_live_settings_preview() {
    let ctx = egui::Context::default();
    let mut app = isolated_app(&ctx, UserPreferences::default());
    app.state.set_tool(Tool::Pencil);
    app.state
        .begin_stroke(Point::new(10, 10), PointerButton::Primary);
    app.state.end_stroke();
    assert!(app.state.undo());
    assert!(app.state.history_flash.is_some());

    // Open Settings -> Accessibility and enable live preview without saving.
    app.state.open_settings_modal();
    app.state
        .set_settings_section(SettingsSection::Accessibility);
    if let ActiveModal::Settings(draft) = &mut app.state.modal {
        draft.strong_focus_and_reduced_flash = true;
    }
    let out = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    // Live preview applied reduced_flash -> history_flash rectangle must not be painted.
    assert!(theme::active_a11y(&ctx).reduced_flash);
    let flash_stroke_present = out.shapes.iter().any(|c| {
        matches!(
            &c.shape,
            egui::Shape::Rect(r)
                if r.stroke_kind == egui::StrokeKind::Inside
                    && (r.stroke.width - 2.0).abs() < f32::EPSILON
        )
    });
    assert!(
        !flash_stroke_present,
        "history flash should be suppressed during live reduced-flash preview"
    );
}

#[test]
fn live_preview_switches_theme_and_cancel_reverts_cleanly() {
    let ctx = egui::Context::default();
    let mut app = isolated_app(&ctx, UserPreferences::default());
    run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    assert_eq!(theme::active_theme(&ctx), UiTheme::DawnSignalis);

    app.state.open_settings_modal();
    app.state
        .set_settings_section(SettingsSection::Accessibility);
    if let ActiveModal::Settings(draft) = &mut app.state.modal {
        draft.set_accessible_ui_mode(true);
        draft.theme = UiTheme::A11yLight;
    }
    run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    assert_eq!(theme::active_theme(&ctx), UiTheme::A11yLight);
    assert!(!ctx.global_style().visuals.dark_mode);

    app.state.close_modal();
    run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    assert_eq!(theme::active_theme(&ctx), UiTheme::DawnSignalis);
    assert!(ctx.global_style().visuals.dark_mode);
}

#[test]
fn tab_focus_on_current_timeline_tile_paints_static_2pt_outer_spark_ring() {
    let ctx = egui::Context::default();
    let mut app = isolated_app(&ctx, a11y_prefs(UiTheme::A11yDark));
    let palette = theme::palette_for(UiTheme::A11yDark);
    let init = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);

    // Locate the current timeline tile rect (64x54 filled with `panel` and stroked `spark` inside).
    let current_tile_rect = init
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == palette.panel
                    && (r.rect.width() - 64.0).abs() < 0.5
                    && (r.rect.height() - 54.0).abs() < 0.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("current timeline tile rect rendered");

    // Tab forward until focus specifically lands on the current timeline tile.
    let mut saw_tile_focus_ring = false;
    for _ in 0..80 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1024.0, 768.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.render_ui(ui));
        out.textures_delta.clear();
        if out.shapes.iter().any(|c| {
            matches!(
                &c.shape,
                egui::Shape::Rect(r)
                    if r.stroke_kind == egui::StrokeKind::Outside
                        && (r.stroke.width - theme::FOCUS_RING_WIDTH).abs() < f32::EPSILON
                        && r.stroke.color == palette.spark
                        && (r.rect.min - current_tile_rect.min).length() < 0.5
                        && (r.rect.max - current_tile_rect.max).length() < 0.5
            )
        }) {
            saw_tile_focus_ring = true;
            break;
        }
    }
    assert!(
        saw_tile_focus_ring,
        "expected static 2pt outer spark focus ring around current timeline tile {current_tile_rect:?}"
    );
}
