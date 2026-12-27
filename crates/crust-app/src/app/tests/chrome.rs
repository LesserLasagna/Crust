use eframe::egui;

use super::PaintApp;
use crate::theme;

fn render_shapes(app: &mut PaintApp) -> Vec<egui::Shape> {
    fn push_shape(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
        if let egui::Shape::Vec(nested) = shape {
            for child in nested {
                push_shape(child, out);
            }
        } else {
            out.push(shape.clone());
        }
    }

    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 768.0),
            )),
            ..Default::default()
        },
        |ui| app.render_ui(ui),
    );
    let mut shapes = Vec::new();
    for clipped in &output.shapes {
        push_shape(&clipped.shape, &mut shapes);
    }
    output.textures_delta.clear();
    shapes
}

#[test]
fn palette_16_grid_fits_all_16_swatches_inside_sidebar() {
    let mut app = PaintApp::new();
    let shapes = render_shapes(&mut app);

    let swatch_rects: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect_shape)
                if (rect_shape.rect.width() - 18.0).abs() < 0.5
                    && (rect_shape.rect.height() - 18.0).abs() < 0.5
                    && rect_shape.fill != egui::Color32::TRANSPARENT =>
            {
                Some(rect_shape.rect)
            }
            _ => None,
        })
        .collect();

    assert_eq!(
        swatch_rects.len(),
        16,
        "expected all 16 PALETTE_16 swatches to be drawn"
    );
    for rect in &swatch_rects {
        assert!(
            rect.max.x <= 176.0,
            "palette swatch {rect:?} overflows 176pt sidebar"
        );
    }
}

#[test]
fn stroke_section_header_and_slider_rail_contrast() {
    let mut app = PaintApp::new();
    let shapes = render_shapes(&mut app);

    let has_stroke = shapes
        .iter()
        .any(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "STROKE"));
    let has_brush = shapes
        .iter()
        .any(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "BRUSH"));
    assert!(has_stroke, "sidebar should label the size section STROKE");
    assert!(
        !has_brush,
        "sidebar should not label the size section BRUSH"
    );

    let palette = theme::ThemePalette::dawn_signalis();
    let has_viewport_rail = shapes.iter().any(|shape| match shape {
        egui::Shape::Rect(r) => {
            r.rect.max.x <= 176.0
                && r.rect.width() >= 40.0
                && r.rect.height() <= 14.0
                && r.fill == palette.viewport
        }
        _ => false,
    });
    assert!(
        has_viewport_rail,
        "stroke slider rail should use viewport fill for contrast against panel"
    );
    let has_violet_numeric_border = shapes.iter().any(|shape| match shape {
        egui::Shape::Rect(r) => {
            r.rect.max.x <= 176.0
                && r.rect.width() >= 24.0
                && r.rect.width() <= 60.0
                && r.rect.height() >= 14.0
                && r.stroke.color == palette.border_violet
        }
        _ => false,
    });
    assert!(
        has_violet_numeric_border,
        "stroke numeric DragValue should retain hairline outline"
    );
}

#[test]
fn timeline_toggle_chip_uses_selected_fill_when_open() {
    let palette = theme::ThemePalette::dawn_signalis();
    let mut app = PaintApp::new();
    app.state.show_history_timeline = true;
    let open_shapes = render_shapes(&mut app);

    let open_label_pos = open_shapes
        .iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == "Timeline" => Some(t.pos),
            _ => None,
        })
        .expect("Timeline chip visible");
    let open_fill = open_shapes
        .iter()
        .find_map(|s| match s {
            egui::Shape::Rect(r)
                if r.rect.contains(open_label_pos) && (r.rect.width() - 82.0).abs() < 1.0 =>
            {
                Some(r.fill)
            }
            _ => None,
        })
        .expect("Timeline chip background rect");
    assert_eq!(open_fill, palette.accent_coral);
}

fn run_events(
    ctx: &egui::Context,
    app: &mut PaintApp,
    events: Vec<egui::Event>,
) -> Vec<egui::Shape> {
    fn push_shape(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
        if let egui::Shape::Vec(nested) = shape {
            for child in nested {
                push_shape(child, out);
            }
        } else {
            out.push(shape.clone());
        }
    }

    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 768.0),
            )),
            events,
            ..Default::default()
        },
        |ui| app.render_ui(ui),
    );
    let mut shapes = Vec::new();
    for clipped in &out.shapes {
        push_shape(&clipped.shape, &mut shapes);
    }
    out.textures_delta.clear();
    shapes
}

#[test]
fn resting_menu_triggers_are_borderless() {
    let ds = theme::ThemePalette::dawn_signalis();
    let ctx = egui::Context::default();
    let mut app = PaintApp::new_with_ctx(&ctx);
    app.state
        .set_preferences_storage(crate::state::PreferencesStorage::MemoryOnly);
    // Isolate from any persisted developer/test preferences file on disk.
    app.state
        .apply_preferences(crate::preferences::UserPreferences::default());
    let initial_shapes = run_events(&ctx, &mut app, vec![]);
    assert_eq!(ctx.global_style().visuals.panel_fill, ds.ground);

    let file_rect = initial_shapes
        .iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == "File" => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("File menu label visible");
    let has_resting_file_border = initial_shapes.iter().any(|s| match s {
        egui::Shape::Rect(r) => {
            r.rect.contains(file_rect.center())
                && r.rect.width() < 80.0
                && r.rect.height() < 32.0
                && r.stroke.width > 0.0
                && r.stroke.color != egui::Color32::TRANSPARENT
        }
        _ => false,
    });
    assert!(
        !has_resting_file_border,
        "resting File menu trigger should be borderless"
    );
}

#[test]
fn settings_theme_selector_previews_live_reverts_and_saves() {
    let ds = theme::ThemePalette::dawn_signalis();
    let nf = theme::ThemePalette::nocturne_forge();
    let ctx = egui::Context::default();
    let mut app = PaintApp::new_with_ctx(&ctx);
    app.state
        .set_preferences_storage(crate::state::PreferencesStorage::MemoryOnly);
    // Isolate from any persisted developer/test preferences file on disk.
    app.state
        .apply_preferences(crate::preferences::UserPreferences::default());

    let preview_nocturne = |app: &mut PaintApp| {
        app.state.open_settings_modal();
        if let crate::state::ActiveModal::Settings(draft) = &mut app.state.modal {
            draft.theme = crate::preferences::UiTheme::NocturneForge;
        }
        let shapes = run_events(&ctx, app, vec![]);
        assert_eq!(ctx.global_style().visuals.panel_fill, nf.ground);
        assert_eq!(
            ctx.global_style().visuals.window_corner_radius,
            egui::CornerRadius::same(nf.radius_modal)
        );
        shapes
    };

    // Escape reverts live preview to DawnSignalis.
    let _ = preview_nocturne(&mut app);
    let _ = run_events(
        &ctx,
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let _ = run_events(&ctx, &mut app, vec![]);
    assert_eq!(app.state.modal, crate::state::ActiveModal::None);
    assert_eq!(
        app.state.preferences.theme,
        crate::preferences::UiTheme::DawnSignalis
    );
    assert_eq!(ctx.global_style().visuals.panel_fill, ds.ground);

    // Cancel button click reverts live preview to DawnSignalis.
    let modal_shapes = preview_nocturne(&mut app);
    let cancel_pos = modal_shapes
        .iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == "Cancel" => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()).center())
            }
            _ => None,
        })
        .expect("Cancel button visible in Settings modal");
    let _ = run_events(
        &ctx,
        &mut app,
        vec![
            egui::Event::PointerMoved(cancel_pos),
            egui::Event::PointerButton {
                pos: cancel_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = run_events(
        &ctx,
        &mut app,
        vec![egui::Event::PointerButton {
            pos: cancel_pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let _ = run_events(&ctx, &mut app, vec![]);
    assert_eq!(app.state.modal, crate::state::ActiveModal::None);
    assert_eq!(
        app.state.preferences.theme,
        crate::preferences::UiTheme::DawnSignalis
    );
    assert_eq!(ctx.global_style().visuals.panel_fill, ds.ground);
    assert_eq!(
        ctx.global_style().visuals.window_corner_radius,
        egui::CornerRadius::ZERO
    );

    // Save commits NocturneForge and keeps it applied after close.
    let _ = preview_nocturne(&mut app);
    app.state.confirm_settings();
    let _ = run_events(&ctx, &mut app, vec![]);
    assert_eq!(
        app.state.preferences.theme,
        crate::preferences::UiTheme::NocturneForge
    );
    assert_eq!(ctx.global_style().visuals.panel_fill, nf.ground);
    assert_eq!(
        ctx.global_style().visuals.window_corner_radius,
        egui::CornerRadius::same(nf.radius_modal)
    );
}

#[test]
fn menu_item_with_hint_renders_right_aligned_steel_shortcut_hint() {
    let ds = theme::ThemePalette::dawn_signalis();
    let ctx = egui::Context::default();
    theme::apply_theme(&ctx, crate::preferences::UiTheme::DawnSignalis);
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 200.0),
            )),
            ..Default::default()
        },
        |ui| {
            let _ = crate::app::chrome::menu_item_with_hint(
                ui,
                "Save",
                "Ctrl+S",
                true,
                None,
                "Save (Ctrl+S)",
            );
        },
    );
    out.textures_delta.clear();
    let label_pos = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Save" => Some(t.pos),
            _ => None,
        })
        .expect("Save label rendered");
    let (hint_pos, hint_color) = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Ctrl+S" => {
                let col = t.override_text_color.unwrap_or_else(|| {
                    t.galley
                        .job
                        .sections
                        .first()
                        .map_or(egui::Color32::TRANSPARENT, |s| s.format.color)
                });
                Some((t.pos, col))
            }
            _ => None,
        })
        .expect("Ctrl+S hint rendered");
    assert!(hint_pos.x > label_pos.x + 80.0, "hint should align right");
    assert_eq!(hint_color, ds.steel);
}
