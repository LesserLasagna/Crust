use crust_core::{Color, Point, SelectionRect, Tool};
use eframe::egui;

use super::super::tool_options::{
    PIP_STOPS, SIDEBAR_WIDTH, SLIM_RAIL_WIDTH, TEXT_SIZE_PRESETS, snap_text_font_size,
    tool_options_header,
};
use super::PaintApp;
use crate::preferences::{UserPreferences, WorkspaceLayout};
use crate::state::{ActiveModal, ActiveSelection, PreferencesStorage, tool_order};
use crate::theme;

fn run_frame(
    ctx: &egui::Context,
    app: &mut PaintApp,
    screen: egui::Rect,
    ppp: f32,
    events: Vec<egui::Event>,
) -> (
    Vec<egui::epaint::ClippedShape>,
    Option<egui::accesskit::TreeUpdate>,
) {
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
    (out.shapes, out.platform_output.accesskit_update)
}

fn click_at(pos: egui::Pos2) -> Vec<egui::Event> {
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

fn collect_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

fn find_a11y_rect(tree: &egui::accesskit::TreeUpdate, label: &str) -> Option<(egui::Rect, bool)> {
    tree.nodes.iter().find_map(|(_, node)| {
        if node.label() == Some(label) {
            let bounds = node.bounds()?;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "AccessKit bounds in tests fit cleanly inside f32"
            )]
            let rect = egui::Rect::from_min_max(
                egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
            );
            Some((rect, !node.is_disabled()))
        } else {
            None
        }
    })
}

fn new_isolated_app(ctx: &egui::Context, layout: WorkspaceLayout) -> PaintApp {
    let prefs = UserPreferences {
        workspace_layout: layout,
        ..UserPreferences::default()
    };
    let mut app = PaintApp::from_loaded_preferences(ctx, prefs);
    app.state
        .set_preferences_storage(PreferencesStorage::MemoryOnly);
    app
}

#[test]
fn contextual_options_swap_headers_and_controls_across_all_nine_tools() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);

    for tool in tool_order() {
        app.state.tool = tool;
        let (shapes, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
        let texts = collect_texts(&shapes);
        let expected_header = tool_options_header(tool);
        assert!(
            texts.iter().any(|t| t == expected_header),
            "expected header {expected_header} for {tool:?}, got {texts:?}"
        );
        let tree = tree.expect("accesskit tree");
        match tool {
            Tool::Pencil | Tool::Eraser | Tool::Line => {
                assert!(find_a11y_rect(&tree, "Decrease brush size").is_some());
                assert!(find_a11y_rect(&tree, "Increase brush size").is_some());
                assert!(find_a11y_rect(&tree, "Outline").is_none());
            }
            Tool::Rect | Tool::Ellipse => {
                assert!(find_a11y_rect(&tree, "Outline").is_some());
                assert!(find_a11y_rect(&tree, "Filled").is_some());
            }
            Tool::Text => {
                for preset in TEXT_SIZE_PRESETS {
                    assert!(find_a11y_rect(&tree, &format!("{preset} px")).is_some());
                }
                assert!(texts.iter().any(|t| t == "Text size:"));
                assert!(!texts.iter().any(|t| t == "Font size:"));
            }
            Tool::Select => {
                for (label, expected_enabled) in [
                    ("Cut", false),
                    ("Copy", true),
                    ("Paste", true),
                    ("Crop", false),
                    ("Flip H", true),
                    ("Flip V", true),
                ] {
                    let (_, enabled) = find_a11y_rect(&tree, label).expect("select action tile");
                    assert_eq!(
                        enabled, expected_enabled,
                        "{label} enabled mismatch with no selection"
                    );
                }
            }
            Tool::Fill | Tool::Eyedropper => {
                assert!(texts.iter().any(|t| t.starts_with("FG #")));
                assert!(texts.iter().any(|t| t.starts_with("RGB(")));
                assert!(texts.iter().any(|t| t.starts_with("BG #")));
            }
        }
    }
}

#[test]
fn select_grid_enables_cut_and_crop_with_selection_and_dispatches_actions() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    app.state.tool = Tool::Select;
    app.state.selection = Some(ActiveSelection {
        bounds: SelectionRect {
            x: 2,
            y: 2,
            width: 10,
            height: 8,
        },
        floating: None,
    });
    let (_, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    let tree = tree.expect("accesskit tree");
    let (_, cut_enabled) = find_a11y_rect(&tree, "Cut").expect("Cut tile");
    let (crop_rect, crop_enabled) = find_a11y_rect(&tree, "Crop").expect("Crop tile");
    assert!(cut_enabled);
    assert!(crop_enabled);

    let _ = run_frame(&ctx, &mut app, screen, 1.0, click_at(crop_rect.center()));
    assert_eq!(
        (app.state.canvas.width(), app.state.canvas.height()),
        (10, 8)
    );
}

#[test]
fn stamp_preview_overflow_tick_and_pip_gauge_update_brush_size() {
    let ds = theme::ThemePalette::dawn_signalis();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    app.state.set_brush_size(64);
    let (shapes, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    let has_spark_overflow_tick = shapes.iter().any(|c| {
        matches!(
            &c.shape,
            egui::Shape::Rect(r)
                if r.fill == ds.spark
                    && r.rect.max.x <= SIDEBAR_WIDTH
                    && (r.rect.width() - 4.0).abs() < 0.2
                    && (r.rect.height() - 4.0).abs() < 0.2
        )
    });
    assert!(
        has_spark_overflow_tick,
        "64px stamp preview should draw spark overflow tick"
    );

    let tree = tree.expect("accesskit tree");
    let (gauge_rect, _) = find_a11y_rect(&tree, "Brush size gauge 64 px").expect("pip gauge");
    let left_stop = egui::pos2(gauge_rect.left() + 6.0, gauge_rect.center().y);
    let _ = run_frame(&ctx, &mut app, screen, 1.0, click_at(left_stop));
    assert_eq!(app.state.style.size, PIP_STOPS[0]);
}

#[test]
fn reset_colors_button_restores_bw_and_updates_hex_chip() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    app.state.set_primary_color(Color::RED);
    app.state.set_secondary_color(Color::BLUE);
    app.state.set_tool(Tool::Text);
    app.state
        .begin_text_entry(Point::new(4, 4), crate::state::PointerButton::Primary);

    let (shapes, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    assert!(collect_texts(&shapes).iter().any(|t| t == "#FF0000"));
    let tree = tree.expect("accesskit tree");
    let (reset_rect, _) = find_a11y_rect(&tree, "Reset colors").expect("Reset colors button");
    let _ = run_frame(&ctx, &mut app, screen, 1.0, click_at(reset_rect.center()));
    assert_eq!(app.state.primary_color, Color::BLACK);
    assert_eq!(app.state.secondary_color, Color::WHITE);
    assert_eq!(
        app.state.text_entry.as_ref().map(|e| e.color),
        Some(Color::BLACK)
    );
}

#[test]
fn slim_rail_top_strip_renders_all_sixteen_swatches_and_previews_live() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);

    // Open Settings -> Interface and preview SlimRailTopStrip live.
    app.state.open_settings_modal();
    app.state
        .set_settings_section(crate::state::SettingsSection::Interface);
    if let ActiveModal::Settings(draft) = &mut app.state.modal {
        draft.workspace_layout = WorkspaceLayout::SlimRailTopStrip;
    }
    let (preview_shapes, _) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    let swatch_count = preview_shapes
        .iter()
        .filter(|c| {
            matches!(
                &c.shape,
                egui::Shape::Rect(r)
                    if (r.rect.width() - 18.0).abs() < 0.5
                        && (r.rect.height() - 18.0).abs() < 0.5
                        && r.fill != egui::Color32::TRANSPARENT
                        && r.rect.min.y < 120.0
            )
        })
        .count();
    assert_eq!(
        swatch_count, 16,
        "SlimRailTopStrip should expose all 16 palette swatches in the top strip"
    );
    let has_slim_tool_tile = preview_shapes.iter().any(|c| {
        matches!(
            &c.shape,
            egui::Shape::Rect(r)
                if r.rect.max.x <= SLIM_RAIL_WIDTH + 1.0
                    && (r.rect.width() - 36.0).abs() < 0.5
                    && (r.rect.height() - 36.0).abs() < 0.5
        )
    });
    assert!(
        has_slim_tool_tile,
        "slim left rail should render 36x36 tiles"
    );

    // Escape reverts to ContextualSidebar.
    let _ = run_frame(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let (reverted_shapes, _) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    assert_eq!(
        app.state.preferences.workspace_layout,
        WorkspaceLayout::ContextualSidebar
    );
    let has_sidebar_swatches = reverted_shapes
        .iter()
        .filter(|c| {
            matches!(
                &c.shape,
                egui::Shape::Rect(r)
                    if (r.rect.width() - 18.0).abs() < 0.5
                        && (r.rect.height() - 18.0).abs() < 0.5
                        && r.fill != egui::Color32::TRANSPARENT
                        && r.rect.max.x <= SIDEBAR_WIDTH
            )
        })
        .count();
    assert_eq!(has_sidebar_swatches, 16);

    // Save commits SlimRailTopStrip.
    app.state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut app.state.modal {
        draft.workspace_layout = WorkspaceLayout::SlimRailTopStrip;
    }
    app.state.confirm_settings();
    assert_eq!(
        app.state.preferences.workspace_layout,
        WorkspaceLayout::SlimRailTopStrip
    );
}

#[test]
fn brush_dot_cards_contain_all_bitmap_cells_across_dpi_scales() {
    let ds = theme::ThemePalette::dawn_signalis();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 900.0));
    for ppp in [1.0_f32, 0.5_f32, 0.25_f32] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
        app.state.tool = Tool::Pencil;
        app.state.set_brush_size(8);
        let _ = run_frame(&ctx, &mut app, screen, ppp, vec![]);
        let (shapes, tree) = run_frame(&ctx, &mut app, screen, ppp, vec![]);
        let tree = tree.expect("accesskit tree");
        let (card_rect, _) = find_a11y_rect(&tree, "8").expect("preset 8 card");
        let dot_cells: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r)
                    if r.fill == ds.viewport
                        && r.rect.width() <= 4.2
                        && r.rect.height() <= 4.2
                        && r.rect.center().x >= card_rect.left() - 6.0
                        && r.rect.center().x <= card_rect.right() + 6.0
                        && r.rect.center().y >= card_rect.top() - 6.0
                        && r.rect.center().y <= card_rect.bottom() + 6.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        assert!(!dot_cells.is_empty(), "expected dot cells at {ppp} ppp");
        for cell in dot_cells {
            assert!(
                card_rect.expand(0.5).contains_rect(cell),
                "dot cell {cell:?} escaped card {card_rect:?} at {ppp} ppp"
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn saved_slim_rail_layout_loads_on_startup() {
    let base = std::env::temp_dir().join(format!("crust-layout-pref-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let path = base.join("preferences.json");
    let custom = UserPreferences {
        workspace_layout: WorkspaceLayout::SlimRailTopStrip,
        ..UserPreferences::default()
    };
    crate::preferences::save_to_path(&path, &custom).expect("save layout prefs");
    let loaded = crate::preferences::load_from_path(&path);
    assert_eq!(loaded.workspace_layout, WorkspaceLayout::SlimRailTopStrip);
    let ctx = egui::Context::default();
    let app = PaintApp::from_loaded_preferences(&ctx, loaded);
    assert_eq!(
        app.state.preferences.workspace_layout,
        WorkspaceLayout::SlimRailTopStrip
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn snap_text_font_size_steps_cleanly_by_glyph_height() {
    assert_eq!(snap_text_font_size(8, 8), 8);
    assert_eq!(snap_text_font_size(8, 9), 16);
    assert_eq!(snap_text_font_size(8, 15), 16);
    assert_eq!(snap_text_font_size(16, 15), 8);
    assert_eq!(snap_text_font_size(16, 9), 8);
    assert_eq!(snap_text_font_size(16, 24), 24);
    assert_eq!(snap_text_font_size(8, 0), 8);
    assert_eq!(snap_text_font_size(120, 999), 128);
}
