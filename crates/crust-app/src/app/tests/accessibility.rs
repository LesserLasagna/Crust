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
        let mesh_has_inverse = |m: &egui::Mesh| {
            !m.vertices.is_empty()
                && m.vertices
                    .iter()
                    .all(|v| v.color == palette.text_inverse && active_tile_rect.contains(v.pos))
        };
        let shape_has_inverse = |s: &egui::Shape| match s {
            egui::Shape::Mesh(m) => mesh_has_inverse(m),
            egui::Shape::Rect(r) => {
                r.fill == palette.text_inverse && active_tile_rect.contains_rect(r.rect)
            }
            egui::Shape::Vec(children) => children.iter().any(|child| match child {
                egui::Shape::Mesh(m) => mesh_has_inverse(m),
                egui::Shape::Rect(r) => {
                    r.fill == palette.text_inverse && active_tile_rect.contains_rect(r.rect)
                }
                _ => false,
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
    // Live preview applied strong_focus_and_reduced_flash -> history_flash must not be painted.
    assert!(theme::active_a11y(&ctx).strong_focus_and_reduced_flash);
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

fn find_outer_focus_ring(
    shapes: &[egui::epaint::ClippedShape],
    spark: egui::Color32,
    predicate: impl Fn(egui::Rect) -> bool,
) -> Option<(egui::Rect, egui::Rect)> {
    shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Rect(r)
            if r.stroke_kind == egui::StrokeKind::Outside
                && (r.stroke.width - theme::FOCUS_RING_WIDTH).abs() < f32::EPSILON
                && r.stroke.color == spark
                && predicate(r.rect) =>
        {
            Some((r.rect, c.clip_rect))
        }
        _ => None,
    })
}

fn count_primitives(shape: &egui::Shape) -> usize {
    match shape {
        egui::Shape::Vec(items) => items.iter().map(count_primitives).sum(),
        _ => 1,
    }
}

fn send_tab(
    ctx: &egui::Context,
    app: &mut PaintApp,
    size: egui::Vec2,
    shift: bool,
) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size)),
        events: vec![egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                shift,
                ..egui::Modifiers::NONE
            },
        }],
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| app.render_ui(ui));
    out.textures_delta.clear();
    out
}

#[test]
fn standalone_focus_option_shows_save_status_word_for_saved_and_unsaved() {
    let ctx = egui::Context::default();
    let prefs = UserPreferences {
        theme: UiTheme::DawnSignalis,
        strong_focus_and_reduced_flash: true,
        ..UserPreferences::default()
    };
    let mut app = isolated_app(&ctx, prefs);
    let saved_out = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    let saved_visible = saved_out.shapes.iter().any(|c| match &c.shape {
        egui::Shape::Text(t) => t.galley.text() == "Saved" && c.clip_rect.contains(t.pos),
        _ => false,
    });
    assert!(
        saved_visible,
        "expected visible 'Saved' word when only strong_focus_and_reduced_flash is enabled"
    );

    app.state.set_tool(Tool::Pencil);
    app.state
        .begin_stroke(Point::new(4, 4), PointerButton::Primary);
    app.state.end_stroke();
    let unsaved_out = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    let unsaved_visible = unsaved_out.shapes.iter().any(|c| match &c.shape {
        egui::Shape::Text(t) => t.galley.text() == "Unsaved" && c.clip_rect.contains(t.pos),
        _ => false,
    });
    assert!(
        unsaved_visible,
        "expected visible 'Unsaved' word when only strong_focus_and_reduced_flash is enabled"
    );
}

#[test]
fn resize_preview_outline_clips_dash_geometry_at_max_dims_and_zoom() {
    let ctx = egui::Context::default();
    let clip = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.painter().with_clip_rect(clip);
        super::resize_handles::paint_preview_outline(
            &painter,
            egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(64.0, 64.0)),
            64.0,
            16_384,
            16_384,
        );
    });
    out.textures_delta.clear();
    let total_primitives: usize = out.shapes.iter().map(|c| count_primitives(&c.shape)).sum();
    assert!(
        total_primitives > 0 && total_primitives < 1_000,
        "expected clipped resize preview dash count in 1..1000, got {total_primitives}"
    );
}

#[test]
fn focused_settings_text_edit_paints_spark_outer_ring_with_aaa_selection() {
    for theme in [UiTheme::A11yDark, UiTheme::A11yLight] {
        let ctx = egui::Context::default();
        let mut app = isolated_app(&ctx, a11y_prefs(theme));
        let palette = theme::palette_for(theme);
        app.state.open_settings_modal();
        let _ = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
        let out = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
        let (rect, clip) = find_outer_focus_ring(&out.shapes, palette.spark, |r| {
            (r.width() - 90.0).abs() < 4.0 && r.height() >= 18.0
        })
        .unwrap_or_else(|| panic!("expected focused Settings TextEdit outer ring in {theme:?}"));
        assert!(
            clip.contains_rect(rect.expand(theme::FOCUS_RING_WIDTH)),
            "focused Settings TextEdit outer ring {rect:?} clipped by {clip:?} in {theme:?}"
        );
        let selection = ctx.global_style().visuals.selection;
        assert_eq!(selection.stroke.color, palette.text_inverse);
        assert_eq!(selection.bg_fill, palette.accent_coral);
    }
}

#[test]
fn default_settings_help_paragraphs_remain_proportional() {
    let ctx = egui::Context::default();
    let mut app = isolated_app(&ctx, UserPreferences::default());
    app.state.open_settings_modal();
    app.state.set_settings_section(SettingsSection::History);
    let history_out = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    let history_help = history_out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text().contains("Lowering the limit") => {
                Some(&t.galley.job.sections)
            }
            _ => None,
        })
        .expect("History help paragraph rendered");
    assert!(
        history_help
            .iter()
            .all(|s| s.format.font_id.family == egui::FontFamily::Proportional),
        "expected History help text to stay proportional in default theme"
    );

    app.state.set_settings_section(SettingsSection::Privacy);
    let privacy_out = run_frame(&ctx, &mut app, egui::vec2(1024.0, 768.0), 1.0);
    let privacy_help = privacy_out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("Telemetry is off")
                    || t.galley.text().contains("Web builds run 100%") =>
            {
                Some(&t.galley.job.sections)
            }
            _ => None,
        })
        .expect("Privacy help paragraph rendered");
    assert!(
        privacy_help
            .iter()
            .all(|s| s.format.font_id.family == egui::FontFamily::Proportional),
        "expected Privacy help text to stay proportional in default theme"
    );
}

fn find_last_swatch_rect(
    shapes: &[egui::epaint::ClippedShape],
    last_color: egui::Color32,
    max_y: f32,
) -> Option<egui::Rect> {
    shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Rect(r)
            if r.fill == last_color
                && (r.rect.width() - theme::LARGE_TARGET_MIN).abs() < 0.5
                && (r.rect.height() - theme::LARGE_TARGET_MIN).abs() < 0.5
                && r.rect.min.y < max_y =>
        {
            Some(r.rect)
        }
        _ => None,
    })
}

fn assert_final_swatch_ring_unclipped(
    layout: WorkspaceLayout,
    size: egui::Vec2,
    max_y: f32,
    label: &str,
) {
    let last_color = super::to_color32(PALETTE_16[PALETTE_16.len() - 1]);
    let palette = theme::palette_for(UiTheme::A11yDark);
    let ctx = egui::Context::default();
    let mut app = isolated_app(
        &ctx,
        UserPreferences {
            workspace_layout: layout,
            ..a11y_prefs(UiTheme::A11yDark)
        },
    );
    let _ = run_frame(&ctx, &mut app, size, 1.0);
    for _ in 0..80 {
        let out = send_tab(&ctx, &mut app, size, false);
        let Some(target) = find_last_swatch_rect(&out.shapes, last_color, max_y) else {
            continue;
        };
        if find_outer_focus_ring(&out.shapes, palette.spark, |r| {
            (r.min - target.min).length() < 1.0 && (r.size() - target.size()).length() < 1.0
        })
        .is_none()
        {
            continue;
        }
        let settled = run_frame(&ctx, &mut app, size, 1.0);
        let s_target = find_last_swatch_rect(&settled.shapes, last_color, max_y)
            .unwrap_or_else(|| panic!("last {label} swatch missing after settle"));
        let (s_rect, s_clip) = find_outer_focus_ring(&settled.shapes, palette.spark, |r| {
            (r.min - s_target.min).length() < 1.0 && (r.size() - s_target.size()).length() < 1.0
        })
        .unwrap_or_else(|| panic!("last {label} swatch ring missing after settle"));
        assert!(
            s_clip.contains_rect(s_rect.expand(theme::FOCUS_RING_WIDTH)),
            "final {label} swatch ring {s_rect:?} clipped by {s_clip:?}"
        );
        return;
    }
    panic!("did not reach final palette swatch in {label} via Tab");
}

#[test]
fn final_scrolled_palette_swatch_and_timeline_tile_keep_full_focus_ring() {
    assert_final_swatch_ring_unclipped(
        WorkspaceLayout::ContextualSidebar,
        egui::vec2(640.0, 320.0),
        f32::INFINITY,
        "sidebar",
    );
    assert_final_swatch_ring_unclipped(
        WorkspaceLayout::SlimRailTopStrip,
        egui::vec2(320.0, 600.0),
        140.0,
        "top strip",
    );

    let palette = theme::palette_for(UiTheme::A11yDark);
    let ctx = egui::Context::default();
    let mut app = isolated_app(
        &ctx,
        UserPreferences {
            show_history_timeline: true,
            ..a11y_prefs(UiTheme::A11yDark)
        },
    );
    app.state.set_tool(Tool::Pencil);
    for x in 0..8 {
        app.state
            .begin_stroke(Point::new(x, x), PointerButton::Primary);
        app.state.end_stroke();
    }
    let size = egui::vec2(320.0, 480.0);
    // Let initial timeline reveal auto-scroll settle to the final (current) tile first.
    let _ = run_frame(&ctx, &mut app, size, 1.0);
    let _ = run_frame(&ctx, &mut app, size, 1.0);
    let mut focused_tile = false;
    for _ in 0..10 {
        let out = send_tab(&ctx, &mut app, size, true);
        if find_outer_focus_ring(&out.shapes, palette.spark, |r| {
            r.min.y > size.y - 120.0 && r.height() >= 40.0
        })
        .is_some()
        {
            // Advance one frame so Shift+Tab's focus move renders, then one to settle scroll.
            let _ = run_frame(&ctx, &mut app, size, 1.0);
            let settled = run_frame(&ctx, &mut app, size, 1.0);
            let (s_rect, s_clip) = find_outer_focus_ring(&settled.shapes, palette.spark, |sr| {
                sr.min.y > size.y - 120.0 && sr.height() >= 40.0
            })
            .expect("focused timeline tile ring still rendered after settle");
            assert!(
                s_clip.contains_rect(s_rect.expand(theme::FOCUS_RING_WIDTH)),
                "final timeline tile ring {s_rect:?} clipped by {s_clip:?}"
            );
            focused_tile = true;
            break;
        }
    }
    assert!(
        focused_tile,
        "did not focus final history timeline tile via Shift+Tab"
    );
}
