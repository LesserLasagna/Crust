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
            let _ = crate::app::chrome::menu_item_with_hint(ui, "Save", "Ctrl+S", true, None);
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

#[test]
fn dropdown_menu_items_size_tightly_and_fit_at_640_and_360() {
    for width in [640.0_f32, 360.0_f32] {
        for (menu_label, item_label, hint_label) in [
            ("File", "Save As...", "Ctrl+Shift+S"),
            ("Edit", "Settings...", "Ctrl+,"),
        ] {
            let ctx = egui::Context::default();
            let mut app = PaintApp::new_with_ctx(&ctx);
            app.state
                .set_preferences_storage(crate::state::PreferencesStorage::MemoryOnly);
            let run_sz = |app: &mut PaintApp, events: Vec<egui::Event>| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 480.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| app.render_ui(ui),
                );
                let mut texts = Vec::new();
                for c in &out.shapes {
                    if let egui::Shape::Text(t) = &c.shape {
                        texts.push((
                            t.galley.text().to_owned(),
                            egui::Rect::from_min_size(t.pos, t.galley.size()),
                            c.clip_rect,
                        ));
                    }
                }
                out.textures_delta.clear();
                texts
            };
            let texts = run_sz(&mut app, vec![]);
            let trigger = texts
                .iter()
                .find(|(s, _, _)| s == menu_label)
                .expect("menu trigger visible")
                .1
                .center();
            let _ = run_sz(
                &mut app,
                vec![
                    egui::Event::PointerMoved(trigger),
                    egui::Event::PointerButton {
                        pos: trigger,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: trigger,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            let _ = run_sz(&mut app, vec![]);
            let open_texts = run_sz(&mut app, vec![]);
            let (_, item_rect, _) = open_texts
                .iter()
                .find(|(s, _, _)| s == item_label)
                .expect("menu item rendered");
            let (_, hint_rect, hint_clip) = open_texts
                .iter()
                .find(|(s, _, _)| s == hint_label)
                .expect("shortcut hint rendered");
            assert!(hint_rect.left() > item_rect.right());
            assert!(hint_rect.right() <= hint_clip.right() + 0.5);
            assert!(
                hint_rect.right() - item_rect.left() < width - 20.0,
                "dropdown should size tightly instead of stretching across {width}pt"
            );
        }
    }
}

#[test]
fn menu_checkbox_announces_toggled_true_on_click() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let test_item = |ui: &mut egui::Ui, was_checked: bool| {
        crate::app::chrome::menu_item_with_hint(ui, "Pixel Grid", "Ctrl+G", true, Some(was_checked))
    };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0));
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            let _ = test_item(ui, false);
        },
    );
    out.textures_delta.clear();
    let center = egui::pos2(80.0, 12.0);
    let mut click_out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![
                egui::Event::PointerMoved(center),
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            let resp = test_item(ui, false);
            assert!(resp.clicked());
        },
    );
    let checked_node = click_out
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|u| {
            u.nodes
                .iter()
                .find(|(_, n)| n.label() == Some("Pixel Grid (Ctrl+G)"))
        })
        .expect("checkbox AccessKit node present");
    assert_eq!(
        checked_node.1.toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    click_out.textures_delta.clear();
}

#[test]
fn menu_checkbox_announces_toggled_false_on_enter() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0));
    let mut key_out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            let resp = crate::app::chrome::menu_item_with_hint(
                ui,
                "History Timeline",
                "",
                true,
                Some(true),
            );
            resp.request_focus();
        },
    );
    key_out.textures_delta.clear();
    let mut key_fire = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            let resp = crate::app::chrome::menu_item_with_hint(
                ui,
                "History Timeline",
                "",
                true,
                Some(true),
            );
            assert!(resp.clicked());
        },
    );
    let timeline_node = key_fire
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|u| {
            u.nodes
                .iter()
                .find(|(_, n)| n.label() == Some("History Timeline"))
        })
        .expect("History Timeline AccessKit node present");
    assert_eq!(
        timeline_node.1.toggled(),
        Some(egui::accesskit::Toggled::False)
    );
    key_fire.textures_delta.clear();
}

#[test]
fn modal_brackets_wait_for_visible_pass_and_canvas_brackets_stay_unclipped() {
    let ds = theme::ThemePalette::dawn_signalis();
    let count_modal_brackets = |shapes: &[egui::Shape]| {
        shapes
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    egui::Shape::Rect(r)
                        if r.fill == ds.spark
                            && ((r.rect.width() - 8.0).abs() < 0.1
                                && (r.rect.height() - 1.0).abs() < 0.1
                                || (r.rect.width() - 1.0).abs() < 0.1
                                    && (r.rect.height() - 8.0).abs() < 0.1)
                )
            })
            .count()
    };

    // Fresh context capped to one pass: the initial sizing pass emits 0 modal brackets;
    // the settled frame emits all 8 modal bracket arms.
    let ctx = egui::Context::default();
    let prev_max_passes = ctx.options(|o| o.max_passes);
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
    let mut app =
        PaintApp::from_loaded_preferences(&ctx, crate::preferences::UserPreferences::default());
    app.state
        .set_preferences_storage(crate::state::PreferencesStorage::MemoryOnly);
    app.state.open_settings_modal();
    let first_shapes = run_events(&ctx, &mut app, vec![]);
    let first_count = count_modal_brackets(&first_shapes);
    ctx.options_mut(|o| o.max_passes = prev_max_passes);
    let settled_shapes = run_events(&ctx, &mut app, vec![]);
    let settled_count = count_modal_brackets(&settled_shapes);
    // Viewport always emits 8 canvas bracket arms; modal adds 8 more once visible.
    assert_eq!(first_count, 8, "sizing pass should not emit modal brackets");
    assert_eq!(
        settled_count, 16,
        "settled modal should emit all 4 L-reticles"
    );

    // 40x30 canvas at 100% zoom keeps all 4 L-reticle arms strictly inside their clip rect.
    let canvas_ctx = egui::Context::default();
    let mut canvas_app = PaintApp::from_loaded_preferences(
        &canvas_ctx,
        crate::preferences::UserPreferences::default(),
    );
    canvas_app.state.canvas =
        crust_core::Canvas::new(40, 30, crust_core::Color::WHITE).expect("40x30 canvas");
    canvas_app.state.set_zoom(1.0);
    canvas_app.state.texture_dirty = true;
    let mut out = canvas_ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 480.0),
            )),
            ..Default::default()
        },
        |ui| canvas_app.render_ui(ui),
    );
    out.textures_delta.clear();
    let mut visible_arms = 0_usize;
    for clipped in &out.shapes {
        if let egui::Shape::Rect(r) = &clipped.shape
            && r.fill == ds.spark
            && ((r.rect.width() - 8.0).abs() < 0.1 && (r.rect.height() - 1.0).abs() < 0.1
                || (r.rect.width() - 1.0).abs() < 0.1 && (r.rect.height() - 8.0).abs() < 0.1)
        {
            assert!(
                clipped.clip_rect.contains_rect(r.rect),
                "canvas bracket arm {:?} clipped by {:?}",
                r.rect,
                clipped.clip_rect
            );
            visible_arms += 1;
        }
    }
    assert_eq!(visible_arms, 8);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn startup_theme_loads_default_when_missing_and_honors_saved_nocturne_prefs() {
    let base =
        std::env::temp_dir().join(format!("crust-startup-theme-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let path = base.join("preferences.json");

    let ctx_missing = egui::Context::default();
    let missing_prefs = crate::preferences::load_from_path(&path);
    let _app_missing = PaintApp::from_loaded_preferences(&ctx_missing, missing_prefs);
    assert_eq!(
        theme::applied_theme(&ctx_missing),
        Some(crate::preferences::UiTheme::DawnSignalis)
    );

    let custom = crate::preferences::UserPreferences {
        theme: crate::preferences::UiTheme::NocturneForge,
        ..crate::preferences::UserPreferences::default()
    };
    crate::preferences::save_to_path(&path, &custom).expect("save temp preferences");
    let ctx_saved = egui::Context::default();
    let saved_prefs = crate::preferences::load_from_path(&path);
    let _app_saved = PaintApp::from_loaded_preferences(&ctx_saved, saved_prefs);
    assert_eq!(
        theme::applied_theme(&ctx_saved),
        Some(crate::preferences::UiTheme::NocturneForge)
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn theme_transition_refreshes_root_ui_style_on_first_frame() {
    let ds = theme::ThemePalette::dawn_signalis();
    let nf = theme::ThemePalette::nocturne_forge();
    let ctx = egui::Context::default();
    let mut app =
        PaintApp::from_loaded_preferences(&ctx, crate::preferences::UserPreferences::default());
    app.state
        .set_preferences_storage(crate::state::PreferencesStorage::MemoryOnly);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));

    let mut settle = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| app.render_ui(ui),
    );
    settle.textures_delta.clear();

    // Forward transition: Settings preview switches DawnSignalis -> NocturneForge.
    app.state.open_settings_modal();
    if let crate::state::ActiveModal::Settings(draft) = &mut app.state.modal {
        draft.theme = crate::preferences::UiTheme::NocturneForge;
    }
    let mut root_panel_fill = None;
    let mut forward = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            app.render_ui(ui);
            root_panel_fill = Some(ui.style().visuals.panel_fill);
        },
    );
    assert_eq!(root_panel_fill, Some(nf.ground));
    assert!(
        forward
            .viewport_output
            .values()
            .any(|v| v.repaint_delay.is_zero()),
        "theme transition should request an immediate repaint"
    );
    let has_nf_panel = forward
        .shapes
        .iter()
        .any(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == nf.panel));
    assert!(
        has_nf_panel,
        "first forward frame should paint NF panel fill"
    );
    forward.textures_delta.clear();

    // Revert transition: Cancel restores DawnSignalis on the very first frame.
    app.state.modal = crate::state::ActiveModal::None;
    let mut revert_panel_fill = None;
    let mut revert = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            app.render_ui(ui);
            revert_panel_fill = Some(ui.style().visuals.panel_fill);
        },
    );
    assert_eq!(revert_panel_fill, Some(ds.ground));
    let has_ds_ground = revert
        .shapes
        .iter()
        .any(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == ds.ground));
    assert!(
        has_ds_ground,
        "first revert frame should paint DS ground fill"
    );
    revert.textures_delta.clear();
}

#[test]
fn status_badge_icon_and_label_do_not_overlap_at_half_dpi() {
    let ds = theme::ThemePalette::dawn_signalis();
    let ctx = egui::Context::default();
    let mut app =
        PaintApp::from_loaded_preferences(&ctx, crate::preferences::UserPreferences::default());
    app.state
        .set_preferences_storage(crate::state::PreferencesStorage::MemoryOnly);
    assert!(
        app.state.canvas.set_pixel(0, 0, crust_core::Color::BLACK),
        "mark canvas dirty"
    );

    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 768.0),
            )),
            viewports: std::iter::once((
                egui::ViewportId::ROOT,
                egui::ViewportInfo {
                    native_pixels_per_point: Some(0.5),
                    ..Default::default()
                },
            ))
            .collect(),
            ..Default::default()
        },
        |ui| app.render_ui(ui),
    );
    out.textures_delta.clear();

    let label_pos = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "modified" => Some(t.pos),
            _ => None,
        })
        .expect("modified status badge label rendered");
    let icon_cells: Vec<egui::Rect> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == ds.status_waiting
                    && r.rect.center().y >= label_pos.y - 10.0
                    && r.rect.center().y <= label_pos.y + 24.0
                    && r.rect.width() <= 2.5
                    && r.rect.height() <= 2.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    assert!(!icon_cells.is_empty(), "status badge icon pixels rendered");
    for cell in icon_cells {
        assert!(
            cell.max.x <= label_pos.x,
            "status icon cell {cell:?} overlaps label at x={}",
            label_pos.x
        );
    }
}

#[test]
fn selection_handles_paint_above_canvas_corner_reticles() {
    let ds = theme::ThemePalette::dawn_signalis();
    let ctx = egui::Context::default();
    let mut app =
        PaintApp::from_loaded_preferences(&ctx, crate::preferences::UserPreferences::default());
    app.state.canvas =
        crust_core::Canvas::new(40, 30, crust_core::Color::WHITE).expect("40x30 canvas");
    app.state.set_zoom(1.0);
    app.state.texture_dirty = true;
    app.state.selection = Some(crate::state::ActiveSelection {
        bounds: crust_core::SelectionRect::new(0, 0, 40, 30).expect("full-canvas selection rect"),
        floating: None,
    });
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));

    let mut first = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| app.render_ui(ui),
    );
    first.textures_delta.clear();
    let nw_corner = app.canvas_rect.expect("canvas_rect populated").left_top();

    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(nw_corner)],
            ..Default::default()
        },
        |ui| app.render_ui(ui),
    );
    out.textures_delta.clear();

    let last_reticle = out
        .shapes
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == ds.spark
                    && ((r.rect.width() - 8.0).abs() < 0.1
                        && (r.rect.height() - 1.0).abs() < 0.1
                        || (r.rect.width() - 1.0).abs() < 0.1
                            && (r.rect.height() - 8.0).abs() < 0.1) =>
            {
                Some(i)
            }
            _ => None,
        })
        .next_back()
        .expect("canvas corner reticles rendered");

    let handle_indices: Vec<usize> = out
        .shapes
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match &c.shape {
            egui::Shape::Rect(r)
                if (r.fill == ds.accent_coral || r.fill == ds.spark)
                    && (r.rect.width() - 6.0).abs() < 0.1
                    && (r.rect.height() - 6.0).abs() < 0.1 =>
            {
                Some(i)
            }
            _ => None,
        })
        .collect();
    assert_eq!(handle_indices.len(), 8, "all 8 selection handles rendered");
    let has_hovered_nw = out.shapes.iter().any(|c| {
        matches!(
            &c.shape,
            egui::Shape::Rect(r)
                if r.fill == ds.accent_coral
                    && (r.rect.width() - 6.0).abs() < 0.1
                    && (r.rect.height() - 6.0).abs() < 0.1
        )
    });
    assert!(has_hovered_nw, "hovered NW handle rendered in accent_coral");
    assert!(
        handle_indices[0] > last_reticle,
        "selection handles ({handle_indices:?}) must paint after canvas reticles ({last_reticle})"
    );
}

#[test]
fn selection_east_handle_wins_drag_over_canvas_resize_handle() {
    let ds = theme::ThemePalette::dawn_signalis();
    let ctx = egui::Context::default();
    let mut app =
        PaintApp::from_loaded_preferences(&ctx, crate::preferences::UserPreferences::default());
    app.state.canvas =
        crust_core::Canvas::new(40, 30, crust_core::Color::WHITE).expect("40x30 canvas");
    app.state.set_zoom(1.0);
    app.state.texture_dirty = true;
    app.state.selection = Some(crate::state::ActiveSelection {
        bounds: crust_core::SelectionRect::new(0, 0, 40, 30).expect("full-canvas selection rect"),
        floating: None,
    });
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));
    let run = |app: &mut PaintApp, events: Vec<egui::Event>| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        out.textures_delta.clear();
        out.shapes
    };

    let _ = run(&mut app, vec![]);
    let _ = run(&mut app, vec![]);
    let canvas = app.canvas_rect.expect("canvas_rect populated");
    let press = egui::pos2(canvas.right() + 2.5, canvas.center().y);
    let drag_to = egui::pos2(canvas.right() - 10.5, canvas.center().y);

    let _ = run(&mut app, vec![egui::Event::PointerMoved(press)]);
    let _ = run(
        &mut app,
        vec![egui::Event::PointerButton {
            pos: press,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let _ = run(&mut app, vec![egui::Event::PointerMoved(drag_to)]);
    let _ = run(
        &mut app,
        vec![egui::Event::PointerButton {
            pos: drag_to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let final_shapes = run(&mut app, vec![]);

    assert_eq!(app.state.canvas.width(), 40, "document width unchanged");
    assert_eq!(app.state.canvas.height(), 30, "document height unchanged");
    let sel_w = app
        .state
        .selection_outline_rect()
        .expect("selection remains")
        .2;
    assert!(sel_w < 40, "expected selection width < 40, got {sel_w}");

    let last_reticle = final_shapes
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == ds.spark
                    && ((r.rect.width() - 8.0).abs() < 0.1
                        && (r.rect.height() - 1.0).abs() < 0.1
                        || (r.rect.width() - 1.0).abs() < 0.1
                            && (r.rect.height() - 8.0).abs() < 0.1) =>
            {
                Some(i)
            }
            _ => None,
        })
        .next_back()
        .expect("canvas corner reticles rendered");
    let first_handle = final_shapes
        .iter()
        .enumerate()
        .find_map(|(i, c)| match &c.shape {
            egui::Shape::Rect(r)
                if (r.fill == ds.accent_coral || r.fill == ds.spark)
                    && (r.rect.width() - 6.0).abs() < 0.1
                    && (r.rect.height() - 6.0).abs() < 0.1 =>
            {
                Some(i)
            }
            _ => None,
        })
        .expect("selection handles rendered");
    assert!(first_handle > last_reticle);
}

fn assert_status_bar_glyphs_fit_at_dpi(
    ds: theme::ThemePalette,
    shapes: &[egui::epaint::ClippedShape],
    ppp: f32,
) -> egui::Rect {
    let max_cell = (1.0 / ppp).max(1.0) + 0.2;
    let (tl_rect, tl_color) = shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Timeline" => Some((
                egui::Rect::from_min_size(t.pos, t.galley.size()),
                t.override_text_color.unwrap_or(ds.viewport),
            )),
            _ => None,
        })
        .expect("Timeline chip text rendered");
    let chip_rect = shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.rect.contains_rect(tl_rect)
                    && r.fill == ds.accent_coral
                    && r.rect.width() < 200.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("Timeline toggle chip rect rendered");
    let chevron_cells: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == tl_color
                    && r.rect.width() <= max_cell
                    && r.rect.height() <= max_cell
                    && r.rect.center().x > tl_rect.right()
                    && r.rect.center().y >= chip_rect.top() - 30.0
                    && r.rect.center().y <= chip_rect.bottom() + 30.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    assert!(!chevron_cells.is_empty(), "chevron cells at ppp={ppp}");
    let mut group_max_x = tl_rect.right();
    for cell in &chevron_cells {
        assert!(
            chip_rect.expand(0.1).contains_rect(*cell),
            "chevron cell {cell:?} escapes chip {chip_rect:?} at ppp={ppp}"
        );
        group_max_x = group_max_x.max(cell.right());
    }
    let group_center = f32::midpoint(tl_rect.left(), group_max_x);
    assert!(
        (group_center - chip_rect.center().x).abs() <= 2.5,
        "Timeline group center {group_center} drifts from chip center {} at ppp={ppp}",
        chip_rect.center().x
    );
    let mod_pos = shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "modified" => Some(t.pos),
            _ => None,
        })
        .expect("modified label rendered");
    for c in shapes {
        if let egui::Shape::Rect(r) = &c.shape
            && r.fill == ds.status_waiting
            && r.rect.width() <= max_cell
            && r.rect.height() <= max_cell
            && r.rect.center().y >= chip_rect.top() - 20.0
            && r.rect.center().y <= chip_rect.bottom() + 20.0
        {
            assert!(
                r.rect.max.x <= mod_pos.x,
                "status icon {r:?} overlaps label at x={} (ppp={ppp})",
                mod_pos.x
            );
        }
    }
    chip_rect
}

fn assert_collapse_and_checkbox_fit_at_dpi(
    ds: theme::ThemePalette,
    screen: egui::Rect,
    chip_rect: egui::Rect,
    shapes: &[egui::epaint::ClippedShape],
    menu_shapes: &[egui::epaint::ClippedShape],
    ppp: f32,
) {
    let max_cell = (1.0 / ppp).max(1.0) + 0.2;
    let btn_max_cell = (2.0_f32 / ppp).max(2.0) + 0.2;
    let collapse_btn = shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == ds.ground
                    && r.rect.bottom() < chip_rect.top()
                    && r.rect.left() > screen.width() - 80.0
                    && r.rect.height() <= 40.0
                    && r.rect.width() <= 44.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .next_back()
        .expect("timeline collapse button rect rendered");
    let collapse_cells: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == ds.text
                    && r.rect.width() <= btn_max_cell
                    && r.rect.height() <= btn_max_cell
                    && r.rect.center().x >= collapse_btn.left() - 20.0
                    && r.rect.center().y >= collapse_btn.top() - 20.0
                    && r.rect.center().y <= collapse_btn.bottom() + 20.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    assert!(!collapse_cells.is_empty(), "collapse cells at ppp={ppp}");
    for cell in collapse_cells {
        assert!(
            collapse_btn.expand(0.1).contains_rect(cell),
            "collapse cell {cell:?} escapes button {collapse_btn:?} at ppp={ppp}"
        );
    }
    let grid_rect = menu_shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Pixel Grid" => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("Pixel Grid menu item rendered");
    let check_box = menu_shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == ds.viewport
                    && r.stroke.color == ds.accent_coral
                    && r.rect.right() <= grid_rect.left()
                    && (r.rect.center().y - grid_rect.center().y).abs() < 4.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("Pixel Grid checkbox rect rendered");
    let check_cells: Vec<egui::Rect> = menu_shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == ds.accent_coral
                    && r.rect.width() <= max_cell
                    && r.rect.height() <= max_cell
                    && r.rect.center().x <= grid_rect.left()
                    && (r.rect.center().y - grid_rect.center().y).abs() < 20.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    assert!(!check_cells.is_empty(), "check cells at ppp={ppp}");
    for cell in check_cells {
        assert!(
            check_box.expand(0.1).contains_rect(cell),
            "check cell {cell:?} escapes box {check_box:?} at ppp={ppp}"
        );
    }
}

#[test]
fn compact_glyphs_fit_inside_controls_at_1x_half_and_quarter_dpi() {
    let ds = theme::ThemePalette::dawn_signalis();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));

    for ppp in [1.0_f32, 0.5, 0.25] {
        let ctx = egui::Context::default();
        let mut app =
            PaintApp::from_loaded_preferences(&ctx, crate::preferences::UserPreferences::default());
        app.state
            .set_preferences_storage(crate::state::PreferencesStorage::MemoryOnly);
        assert!(
            app.state.canvas.set_pixel(0, 0, crust_core::Color::BLACK),
            "mark canvas dirty"
        );
        app.state.show_pixel_grid = true;
        app.state.show_history_timeline = true;
        let run = |app: &mut PaintApp, events: Vec<egui::Event>| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    viewports: std::iter::once((
                        egui::ViewportId::ROOT,
                        egui::ViewportInfo {
                            native_pixels_per_point: Some(ppp),
                            ..Default::default()
                        },
                    ))
                    .collect(),
                    events,
                    ..Default::default()
                },
                |ui| app.render_ui(ui),
            );
            out.textures_delta.clear();
            out.shapes
        };

        let _ = run(&mut app, vec![]);
        let shapes = run(&mut app, vec![]);
        let chip_rect = assert_status_bar_glyphs_fit_at_dpi(ds, &shapes, ppp);
        let view_pos = shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "View" => {
                    Some(egui::Rect::from_min_size(t.pos, t.galley.size()).center())
                }
                _ => None,
            })
            .expect("View menu button rendered");
        let _ = run(
            &mut app,
            vec![
                egui::Event::PointerMoved(view_pos),
                egui::Event::PointerButton {
                    pos: view_pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: view_pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let _ = run(&mut app, vec![]);
        let menu_shapes = run(&mut app, vec![]);
        assert_collapse_and_checkbox_fit_at_dpi(ds, screen, chip_rect, &shapes, &menu_shapes, ppp);
    }
}

fn primary_click_events(pos: egui::Pos2) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

#[test]
fn edit_dropdown_scrolls_and_reaches_settings_at_290pt_height() {
    let ctx = egui::Context::default();
    let mut app =
        PaintApp::from_loaded_preferences(&ctx, crate::preferences::UserPreferences::default());
    app.state
        .set_preferences_storage(crate::state::PreferencesStorage::MemoryOnly);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 290.0));
    let run = |app: &mut PaintApp, events: Vec<egui::Event>| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        out.textures_delta.clear();
        out.shapes
    };

    let shapes = run(&mut app, vec![]);
    let edit_pos = shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Edit" => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()).center())
            }
            _ => None,
        })
        .expect("Edit menu button rendered");
    let _ = run(&mut app, primary_click_events(edit_pos));
    let _ = run(&mut app, vec![]);
    let open_shapes = run(&mut app, vec![]);
    let undo_pos = open_shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Undo" => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()).center())
            }
            _ => None,
        })
        .expect("Undo visible in Edit dropdown");
    let _ = run(
        &mut app,
        vec![
            egui::Event::PointerMoved(undo_pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -320.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ],
    );
    let scrolled_shapes = run(&mut app, vec![]);
    let (settings_rect, settings_clip) = scrolled_shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Settings..." => Some((
                egui::Rect::from_min_size(t.pos, t.galley.size()),
                c.clip_rect,
            )),
            _ => None,
        })
        .expect("Settings... reachable after scrolling Edit dropdown");
    assert!(
        settings_rect.bottom() <= screen.bottom()
            && settings_rect.bottom() <= settings_clip.bottom() + 0.5,
        "Settings... ({settings_rect:?}) clipped by viewport ({screen:?}) or {settings_clip:?}"
    );
    let _ = run(&mut app, primary_click_events(settings_rect.center()));
    assert!(matches!(
        app.state.modal,
        crate::state::ActiveModal::Settings(_)
    ));
}

#[test]
fn update_restart_and_reload_guard_dirty_canvas_with_confirm_unsaved() {
    let mut app = PaintApp::new();
    app.state.canvas.set_pixel(0, 0, crust_core::Color::BLACK);
    assert!(app.state.canvas.is_dirty());

    app.state
        .request_update_restart(std::path::PathBuf::from("/tmp/crust-updated"));
    assert_eq!(
        app.state.modal,
        crate::state::ActiveModal::ConfirmUnsaved {
            action: crate::state::PendingAction::RestartForUpdate,
        }
    );
    app.state.confirm_unsaved_cancel();
    assert_eq!(app.state.modal, crate::state::ActiveModal::None);

    app.state.request_update_reload();
    assert_eq!(
        app.state.modal,
        crate::state::ActiveModal::ConfirmUnsaved {
            action: crate::state::PendingAction::ReloadForUpdate,
        }
    );
}

#[test]
fn failed_update_relaunch_keeps_window_open_and_surfaces_error() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.exit_action = crate::state::ExitAction::Restart(std::path::PathBuf::from(
        "/nonexistent/crust-updated-binary-for-test",
    ));

    let cmds = crate::app::tests::run_frame_commands(&ctx, &mut app, egui::RawInput::default());
    assert_eq!(app.state.exit_action, crate::state::ExitAction::None);
    assert!(!cmds.contains(&egui::ViewportCommand::Close));
    assert!(
        app.state.status_message.contains("Restart failed:"),
        "expected restart error in status_message, got: {}",
        app.state.status_message
    );
}

#[test]
fn auto_update_preference_controls_startup_check() {
    let ctx = egui::Context::default();
    let disabled = PaintApp::from_loaded_preferences(
        &ctx,
        crate::preferences::UserPreferences {
            auto_update: false,
            ..crate::preferences::UserPreferences::default()
        },
    );
    assert!(disabled.update_rx.is_none());
    assert_eq!(disabled.state.modal, crate::state::ActiveModal::None);

    let enabled = PaintApp::from_loaded_preferences(
        &ctx,
        crate::preferences::UserPreferences {
            auto_update: true,
            ..crate::preferences::UserPreferences::default()
        },
    );
    assert!(enabled.update_rx.is_some());
    assert_eq!(enabled.state.modal, crate::state::ActiveModal::None);
}
