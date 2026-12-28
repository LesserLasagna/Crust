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
        // Active tool tile uses `text_inverse` over `accent_coral` (both icon pixels and hotkey).
        let active_tile_rect = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Rect(r)
                    if r.fill == palette.accent_coral
                        && r.rect.width() > 30.0
                        && r.rect.height() > 30.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("active tool tile filled with accent_coral");
        let shape_has_inverse = |s: &egui::Shape| match s {
            egui::Shape::Rect(r) => {
                r.fill == palette.text_inverse && active_tile_rect.contains_rect(r.rect)
            }
            egui::Shape::Vec(children) => children.iter().any(|child| {
                matches!(
                    child,
                    egui::Shape::Rect(r)
                        if r.fill == palette.text_inverse && active_tile_rect.contains_rect(r.rect)
                )
            }),
            _ => false,
        };
        assert!(
            out.shapes.iter().any(|c| shape_has_inverse(&c.shape)),
            "expected selected tool tile icon in {theme:?} to use text_inverse {:?}, not viewport {:?}",
            palette.text_inverse,
            palette.viewport
        );
        let has_inverse_hotkey = out.shapes.iter().any(|c| match &c.shape {
            egui::Shape::Text(t) if active_tile_rect.contains(t.pos) => t
                .galley
                .job
                .sections
                .iter()
                .all(|s| s.format.color == palette.text_inverse),
            _ => false,
        });
        assert!(
            has_inverse_hotkey,
            "expected selected tool tile hotkey in {theme:?} to use text_inverse {:?}",
            palette.text_inverse
        );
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
    assert!(
        app.state.history_flash.is_none(),
        "pending history_flash must be cleared so Cancel cannot replay it"
    );
    app.state.close_modal();
    let after_cancel = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    assert!(app.state.history_flash.is_none());
    let replayed = after_cancel.shapes.iter().any(|c| {
        matches!(
            &c.shape,
            egui::Shape::Rect(r)
                if r.stroke_kind == egui::StrokeKind::Inside
                    && (r.stroke.width - 2.0).abs() < f32::EPSILON
        )
    });
    assert!(
        !replayed,
        "canceled reduced-flash preview must not replay cleared history flash"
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

fn srgb_luminance(color: egui::Color32) -> f64 {
    let ch = |b: u8| {
        let s = f64::from(b) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.0722_f64.mul_add(
        ch(color.b()),
        0.2126_f64.mul_add(ch(color.r()), 0.7152 * ch(color.g())),
    )
}

fn wcag_contrast(fg: egui::Color32, bg: egui::Color32) -> f64 {
    let lf = srgb_luminance(fg);
    let lb = srgb_luminance(bg);
    (lf.max(lb) + 0.05) / (lf.min(lb) + 0.05)
}

#[test]
fn redoable_timeline_label_preserves_aaa_contrast_in_a11y_themes() {
    for theme in [UiTheme::A11yDark, UiTheme::A11yLight] {
        let ctx = egui::Context::default();
        let mut app = isolated_app(&ctx, a11y_prefs(theme));
        app.state.set_tool(Tool::Pencil);
        app.state
            .begin_stroke(Point::new(4, 4), PointerButton::Primary);
        app.state.end_stroke();
        assert!(app.state.undo());

        let palette = theme::palette_for(theme);
        let out = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
        let pencil_label_color = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "Pencil" => {
                    t.galley.job.sections.first().map(|s| s.format.color)
                }
                _ => None,
            })
            .expect("redoable Pencil timeline label rendered");
        // Composite label color over tile background (`palette.viewport`).
        let alpha = f32::from(pencil_label_color.a()) / 255.0;
        let mix = |fg: u8, bg: u8| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "composited sRGB channel stays strictly inside 0..=255"
            )]
            {
                (f32::from(fg).mul_add(alpha, f32::from(bg) * (1.0 - alpha))).round() as u8
            }
        };
        let composited = egui::Color32::from_rgb(
            mix(pencil_label_color.r(), palette.viewport.r()),
            mix(pencil_label_color.g(), palette.viewport.g()),
            mix(pencil_label_color.b(), palette.viewport.b()),
        );
        let ratio = wcag_contrast(composited, palette.viewport);
        assert!(
            ratio >= 7.0,
            "redoable timeline label in {theme:?} fell below AAA: {ratio:.2}:1 ({pencil_label_color:?} over {:?})",
            palette.viewport
        );
    }
}

#[test]
fn resize_preview_outline_draws_dual_tone_contrast_strokes() {
    let ctx = egui::Context::default();
    theme::apply_visual_state(
        &ctx,
        theme::AppliedVisualState {
            theme: UiTheme::A11yLight,
            a11y: a11y_prefs(UiTheme::A11yLight).effective_accessibility(),
        },
    );
    let palette = theme::palette_for(UiTheme::A11yLight);
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        super::resize_handles::paint_preview_outline(
            ui.painter(),
            egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 80.0)),
            1.0,
            60,
            40,
        );
    });
    out.textures_delta.clear();
    let has_color = |target: egui::Color32| {
        out.shapes.iter().any(|c| match &c.shape {
            egui::Shape::LineSegment { stroke, .. } => stroke.color == target,
            egui::Shape::Vec(v) => v.iter().any(
                |s| matches!(s, egui::Shape::LineSegment { stroke, .. } if stroke.color == target),
            ),
            _ => false,
        })
    };
    assert!(
        has_color(palette.text_inverse),
        "expected inverse backdrop stroke for inward resize preview"
    );
    assert!(
        has_color(palette.spark),
        "expected spark dashed stroke for inward resize preview"
    );
}

#[test]
fn top_bar_save_button_shows_visible_status_word_in_a11y_mode() {
    let ctx = egui::Context::default();
    let mut app = isolated_app(&ctx, a11y_prefs(UiTheme::A11yLight));
    let clean = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    assert!(
        clean
            .shapes
            .iter()
            .any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "Saved")),
        "expected visible 'Saved' word beside top-bar save icon in A11y mode"
    );

    app.state.set_tool(Tool::Pencil);
    app.state
        .begin_stroke(Point::new(1, 1), PointerButton::Primary);
    app.state.end_stroke();
    let dirty = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    assert!(
        dirty
            .shapes
            .iter()
            .any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "Unsaved")),
        "expected visible 'Unsaved' word beside top-bar save icon when dirty in A11y mode"
    );
}

#[test]
fn modal_buttons_paint_2pt_outer_focus_ring_when_focused() {
    let ctx = egui::Context::default();
    let prefs = a11y_prefs(UiTheme::A11yDark);
    theme::apply_visual_state(
        &ctx,
        theme::AppliedVisualState {
            theme: prefs.theme,
            a11y: prefs.effective_accessibility(),
        },
    );
    let palette = theme::palette_for(UiTheme::A11yDark);
    // Focus primary button, then secondary button, and verify each emits a 2pt outside spark ring.
    let mut out1 = ctx.run_ui(egui::RawInput::default(), |ui| {
        let r = super::forge_primary_button(ui, "Save");
        r.request_focus();
        let _ = super::forge_secondary_button(ui, "Cancel");
    });
    out1.textures_delta.clear();
    let mut out2 = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _ = super::forge_primary_button(ui, "Save");
        let _ = super::forge_secondary_button(ui, "Cancel");
    });
    out2.textures_delta.clear();
    let has_ring = |out: &egui::FullOutput| {
        out.shapes.iter().any(|c| {
            matches!(
                &c.shape,
                egui::Shape::Rect(r)
                    if r.stroke_kind == egui::StrokeKind::Outside
                        && (r.stroke.width - theme::FOCUS_RING_WIDTH).abs() < f32::EPSILON
                        && r.stroke.color == palette.spark
            )
        })
    };
    assert!(
        has_ring(&out2),
        "expected 2pt outside spark focus ring on focused forge_primary_button"
    );
    let mut out3 = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _ = super::forge_primary_button(ui, "Save");
        let r = super::forge_secondary_button(ui, "Cancel");
        r.request_focus();
    });
    out3.textures_delta.clear();
    let mut out4 = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _ = super::forge_primary_button(ui, "Save");
        let _ = super::forge_secondary_button(ui, "Cancel");
    });
    out4.textures_delta.clear();
    assert!(
        has_ring(&out4),
        "expected 2pt outside spark focus ring on focused forge_secondary_button"
    );
}

#[test]
fn dropdown_menu_scroll_reserves_margin_for_outer_focus_ring() {
    let ctx = egui::Context::default();
    let mut app = isolated_app(&ctx, a11y_prefs(UiTheme::A11yDark));
    let palette = theme::palette_for(UiTheme::A11yDark);
    let init = run_frame(&ctx, &mut app, egui::vec2(800.0, 260.0), 1.0);
    let file_pos = init
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "File" => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()).center())
            }
            _ => None,
        })
        .expect("File menu trigger");
    let click = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let raw = |events| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 260.0),
        )),
        events,
        ..Default::default()
    };
    let mut down_out = ctx.run_ui(
        raw(vec![
            egui::Event::PointerMoved(file_pos),
            click(file_pos, true),
        ]),
        |ui| app.render_ui(ui),
    );
    down_out.textures_delta.clear();
    let mut up_out = ctx.run_ui(raw(vec![click(file_pos, false)]), |ui| app.render_ui(ui));
    up_out.textures_delta.clear();

    // Tab into the first menu item and verify its 2pt outer focus ring fits inside its clip rect.
    let mut ring_info = None;
    for _ in 0..10 {
        let mut out = ctx.run_ui(
            raw(vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]),
            |ui| app.render_ui(ui),
        );
        out.textures_delta.clear();
        if let Some((rect, clip)) = out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.stroke_kind == egui::StrokeKind::Outside
                    && (r.stroke.width - theme::FOCUS_RING_WIDTH).abs() < f32::EPSILON
                    && r.stroke.color == palette.spark
                    && r.rect.width() > 120.0 =>
            {
                Some((r.rect, c.clip_rect))
            }
            _ => None,
        }) {
            ring_info = Some((rect, clip));
            break;
        }
    }
    let (rect, clip) = ring_info.expect("focused dropdown menu item with 2pt outer ring");
    assert!(
        clip.contains_rect(rect.expand(theme::FOCUS_RING_WIDTH)),
        "outer focus ring {rect:?} clipped by menu ScrollArea {clip:?}"
    );
}

#[test]
fn slim_rail_top_strip_reveals_newly_focused_offscreen_control() {
    let ctx = egui::Context::default();
    let mut app = isolated_app(
        &ctx,
        UserPreferences {
            workspace_layout: WorkspaceLayout::SlimRailTopStrip,
            ..a11y_prefs(UiTheme::A11yDark)
        },
    );
    let palette = theme::palette_for(UiTheme::A11yDark);
    let size = egui::vec2(320.0, 600.0);
    let _ = run_frame(&ctx, &mut app, size, 1.0);

    let mut revealed = false;
    for _ in 0..50 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size)),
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
        if let Some((rect, clip)) = out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.stroke_kind == egui::StrokeKind::Outside
                    && (r.stroke.width - theme::FOCUS_RING_WIDTH).abs() < f32::EPSILON
                    && r.stroke.color == palette.spark
                    && (r.rect.width() - theme::LARGE_TARGET_MIN).abs() < 0.5
                    && (r.rect.height() - theme::LARGE_TARGET_MIN).abs() < 0.5
                    && r.rect.min.y < 140.0
                    && r.rect.min.y > 28.0 =>
            {
                Some((r.rect, c.clip_rect))
            }
            _ => None,
        }) {
            // Allow one settle frame after scroll_to_rect and confirm it is visible inside clip.
            let settled = run_frame(&ctx, &mut app, size, 1.0);
            if let Some((s_rect, s_clip)) = settled.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Rect(r)
                    if r.stroke_kind == egui::StrokeKind::Outside
                        && (r.stroke.width - theme::FOCUS_RING_WIDTH).abs() < f32::EPSILON
                        && r.stroke.color == palette.spark
                        && (r.rect.width() - theme::LARGE_TARGET_MIN).abs() < 0.5
                        && (r.rect.height() - theme::LARGE_TARGET_MIN).abs() < 0.5
                        && r.rect.min.y < 140.0
                        && r.rect.min.y > 28.0 =>
                {
                    Some((r.rect, c.clip_rect))
                }
                _ => None,
            }) {
                let _ = (rect, clip);
                if s_clip.contains_rect(s_rect.expand(theme::FOCUS_RING_WIDTH)) {
                    revealed = true;
                }
            }
        }
    }
    assert!(
        revealed,
        "expected overflowing SlimRailTopStrip to reveal focused swatch with 2pt outer focus ring"
    );
}

#[test]
fn every_palette_16_color_has_a_distinct_canonical_name() {
    let mut names = std::collections::HashSet::new();
    for color in PALETTE_16 {
        let name = super::tool_options::palette_color_name(color);
        assert_ne!(
            name, "Color",
            "PALETTE_16 color {color:?} fell through to generic fallback name"
        );
        assert!(
            names.insert(name),
            "duplicate canonical palette name '{name}' for {color:?}"
        );
    }
    assert_eq!(names.len(), PALETTE_16.len());
}
