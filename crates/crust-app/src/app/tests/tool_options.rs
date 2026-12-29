use crust_core::{BrushTip, Canvas, Color, Point, SelectionRect, StrokeStyle, Tool};
use eframe::egui;

use super::super::chrome::{SIDEBAR_WIDTH, SLIM_RAIL_WIDTH};
use super::super::tool_options::{PIP_STOPS, TEXT_SIZE_PRESETS, brush_stamp_runs};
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

fn key_tap(key: egui::Key) -> Vec<egui::Event> {
    vec![
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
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

fn find_a11y_node(
    tree: &egui::accesskit::TreeUpdate,
    label: &str,
) -> Option<(egui::accesskit::NodeId, egui::Rect, bool)> {
    tree.nodes.iter().find_map(|(id, node)| {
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
            Some((*id, rect, !node.is_disabled()))
        } else {
            None
        }
    })
}

fn find_a11y_rect(tree: &egui::accesskit::TreeUpdate, label: &str) -> Option<(egui::Rect, bool)> {
    find_a11y_node(tree, label).map(|(_, rect, enabled)| (rect, enabled))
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

fn expected_header_for(tool: Tool) -> &'static str {
    match tool {
        Tool::Pencil => "02 // PENCIL",
        Tool::Eraser => "02 // ERASER",
        Tool::Line => "02 // LINE",
        Tool::Rect => "02 // RECT",
        Tool::Ellipse => "02 // ELLIPSE",
        Tool::Text => "02 // TEXT",
        Tool::Select => "02 // SELECT",
        Tool::Fill => "02 // FILL",
        Tool::Eyedropper => "02 // EYEDROPPER",
    }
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
        let expected_header = expected_header_for(tool);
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
fn brush_stamp_preview_matches_canvas_mask_and_reuses_checker_texture() {
    // 1. Exact pixel-for-pixel mask parity with Canvas::draw_brush_stamp_styled across all 5 tips.
    let side = 75_u32;
    let center = Point::new(37, 37);
    for tip in BrushTip::ALL {
        for size in [1_u16, 2, 3, 4, 5, 8, 9, 16, 32, 64] {
            let style = StrokeStyle::new(size, false).with_tip(tip);
            let mut canvas = Canvas::new(side, side, Color::WHITE).expect("test canvas");
            canvas.draw_brush_stamp_styled(center, Color::BLACK, style);
            let mut expected = std::collections::BTreeSet::new();
            for y in 0..i32::try_from(side).expect("side fits in i32") {
                for x in 0..i32::try_from(side).expect("side fits in i32") {
                    if canvas.get_pixel(x, y) == Some(Color::BLACK) {
                        expected.insert((
                            i64::from(x) - i64::from(center.x),
                            i64::from(y) - i64::from(center.y),
                        ));
                    }
                }
            }
            let mut actual = std::collections::BTreeSet::new();
            for (dy, dx_start, dx_end) in brush_stamp_runs(size, tip) {
                for dx in dx_start..=dx_end {
                    let wx = i64::from(center.x) + dx;
                    let wy = i64::from(center.y) + dy;
                    // `brush_stamp_runs` uses origin (0, 0), and `center = (37, 37)` has even
                    // parity `((37 ^ 37) & 1) == 0`, so world-aligned `Dither` matches identically.
                    assert_eq!((wx ^ wy) & 1, (dx ^ dy) & 1);
                    actual.insert((dx, dy));
                }
            }
            assert_eq!(
                actual, expected,
                "stamp mask mismatch for tip {tip:?} size {size}"
            );
        }
    }

    // 2. Preview uses shared checker texture, preserves 1px/2px active color, and omits 8px corners.
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    let checker_id = app.checker_texture(&ctx).id();
    let active_fg = Color::rgb(0x12, 0x34, 0x56);
    app.state.set_primary_color(active_fg);
    let active_c32 = egui::Color32::from_rgb(0x12, 0x34, 0x56);

    for size in [1_u16, 2, 8] {
        app.state.set_brush_size(size);
        let (shapes, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
        let tree = tree.expect("accesskit tree");
        let (preview_rect, _) =
            find_a11y_rect(&tree, &format!("Stamp preview {size} px")).expect("stamp preview");
        let uses_checker = shapes.iter().any(|c| {
            matches!(
                &c.shape,
                egui::Shape::Mesh(m)
                    if m.texture_id == checker_id
                        && preview_rect.contains(m.calc_bounds().center())
            )
        });
        assert!(
            uses_checker,
            "stamp preview should reuse shared checker texture"
        );

        let stamp_rects: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Mesh(m) if m.texture_id != checker_id => Some(m),
                _ => None,
            })
            .flat_map(|m| m.vertices.as_chunks::<4>().0.iter())
            .filter_map(|q| {
                let rect = egui::Rect::from_points(&[q[0].pos, q[1].pos, q[2].pos, q[3].pos]);
                (q.iter().all(|v| v.color == active_c32) && preview_rect.contains_rect(rect))
                    .then_some(rect)
            })
            .collect();
        assert!(
            !stamp_rects.is_empty(),
            "expected active color stamp pixels for {size} px"
        );
        if size == 8 {
            let mut union = stamp_rects[0];
            for r in &stamp_rects[1..] {
                union = union.union(*r);
            }
            // Circular 8px mask must NOT cover its bounding-box corners.
            let tl = union.min + egui::vec2(0.5, 0.5);
            assert!(
                !stamp_rects.iter().any(|r| r.contains(tl)),
                "8 px circular stamp preview should leave corners transparent"
            );
        }
    }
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
        let egui::Shape::Mesh(m) = &c.shape else {
            return false;
        };
        m.vertices.as_chunks::<4>().0.iter().any(|q| {
            let rect = egui::Rect::from_points(&[q[0].pos, q[1].pos, q[2].pos, q[3].pos]);
            q.iter().all(|v| v.color == ds.spark)
                && rect.max.x <= SIDEBAR_WIDTH
                && (rect.width() - 4.0).abs() < 0.2
                && (rect.height() - 4.0).abs() < 0.2
        })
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
fn pip_gauge_supports_keyboard_and_accesskit_slider_actions() {
    use egui::accesskit::{Action, ActionData, ActionRequest};

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    app.state.set_brush_size(1);

    let (_, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    let tree = tree.expect("accesskit tree");
    let (gauge_id, gauge_rect, _) =
        find_a11y_node(&tree, "Brush size gauge 1 px").expect("pip gauge node");
    let node = tree
        .nodes
        .iter()
        .find_map(|(id, n)| (*id == gauge_id).then_some(n))
        .expect("gauge node");
    assert_eq!(node.role(), egui::accesskit::Role::Slider);
    assert_eq!(node.numeric_value(), Some(1.0));
    assert_eq!(node.value(), Some("1 px"));
    assert_eq!(node.min_numeric_value(), Some(1.0));
    assert_eq!(node.max_numeric_value(), Some(64.0));

    // Focus gauge by clicking it, then drive keyboard navigation.
    let _ = run_frame(&ctx, &mut app, screen, 1.0, click_at(gauge_rect.center()));
    // Center click selects stop near middle; Home resets to 1.
    let _ = run_frame(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::Home));
    assert_eq!(app.state.style.size, PIP_STOPS[0]);
    let _ = run_frame(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::ArrowRight));
    assert_eq!(app.state.style.size, PIP_STOPS[1]);
    let _ = run_frame(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::ArrowUp));
    assert_eq!(app.state.style.size, PIP_STOPS[2]);
    let _ = run_frame(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::End));
    assert_eq!(app.state.style.size, PIP_STOPS[PIP_STOPS.len() - 1]);
    let _ = run_frame(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::ArrowLeft));
    assert_eq!(app.state.style.size, PIP_STOPS[PIP_STOPS.len() - 2]);
    let _ = run_frame(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::ArrowDown));
    assert_eq!(app.state.style.size, PIP_STOPS[PIP_STOPS.len() - 3]);

    // Drive AccessKit slider actions without pointer input.
    let (_, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    let cur = app.state.style.size;
    let (cur_id, _, _) =
        find_a11y_node(&tree.expect("tree"), &format!("Brush size gauge {cur} px"))
            .expect("gauge node");
    let _ = run_frame(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Increment,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: cur_id,
            data: None,
        })],
    );
    assert_eq!(app.state.style.size, PIP_STOPS[PIP_STOPS.len() - 2]);

    let (_, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    let cur = app.state.style.size;
    let (cur_id, _, _) =
        find_a11y_node(&tree.expect("tree"), &format!("Brush size gauge {cur} px"))
            .expect("gauge node");
    let _ = run_frame(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Decrement,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: cur_id,
            data: None,
        })],
    );
    assert_eq!(app.state.style.size, PIP_STOPS[PIP_STOPS.len() - 3]);

    let (_, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    let cur = app.state.style.size;
    let (cur_id, _, _) =
        find_a11y_node(&tree.expect("tree"), &format!("Brush size gauge {cur} px"))
            .expect("gauge node");
    let _ = run_frame(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::SetValue,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: cur_id,
            data: Some(ActionData::NumericValue(12.0)),
        })],
    );
    assert_eq!(app.state.style.size, 12);
}

#[test]
fn text_size_drag_value_increases_monotonically_without_fighting_snapping() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    app.state.tool = Tool::Text;
    app.state.set_font_size(8);

    let (_, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    let tree = tree.expect("accesskit tree");
    let drag_rect = tree
        .nodes
        .iter()
        .find_map(|(_, node)| {
            let b = node.bounds()?;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "AccessKit bounds in tests fit cleanly inside f32"
            )]
            let rect = egui::Rect::from_min_max(
                egui::pos2(b.x0 as f32, b.y0 as f32),
                egui::pos2(b.x1 as f32, b.y1 as f32),
            );
            (node.role() == egui::accesskit::Role::SpinButton && rect.max.x <= SIDEBAR_WIDTH)
                .then_some(rect)
        })
        .expect("Text size DragValue showing 8 px");
    let start = drag_rect.center();

    let _ = run_frame(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![
            egui::Event::PointerMoved(start),
            egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );

    let mut prev = app.state.font_size;
    // Consecutive small increasing drags including repeated positions (simulating smart-aim).
    for dx in [2.0_f32, 4.0, 6.0, 6.0, 10.0, 14.0, 18.0, 18.0, 26.0, 34.0] {
        let pos = egui::pos2(start.x + dx, start.y);
        let _ = run_frame(
            &ctx,
            &mut app,
            screen,
            1.0,
            vec![egui::Event::PointerMoved(pos)],
        );
        let cur = app.state.font_size;
        assert!(
            cur >= prev && cur.is_multiple_of(8),
            "Text size regressed or broke multiple-of-8 invariant at dx={dx}: {prev} -> {cur}"
        );
        prev = cur;
    }
    let _ = run_frame(
        &ctx,
        &mut app,
        screen,
        1.0,
        vec![egui::Event::PointerButton {
            pos: egui::pos2(start.x + 34.0, start.y),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(
        app.state.font_size > 8,
        "expected increasing drag to raise Text size above 8 px, got {}",
        app.state.font_size
    );
}

#[test]
fn contextual_sidebar_scrolls_last_palette_row_into_view_at_360pt_height() {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 360.0));
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    app.state.tool = Tool::Ellipse;
    let initial_primary = app.state.primary_color;

    let last_swatch_color = crust_core::PALETTE_16[15];
    let last_c32 = egui::Color32::from_rgb(
        last_swatch_color.r,
        last_swatch_color.g,
        last_swatch_color.b,
    );

    // Scroll down over the left sidebar several ticks so the bottom palette row comes into view.
    let sidebar_center = egui::pos2(SIDEBAR_WIDTH * 0.5, 180.0);
    for _ in 0..8 {
        let _ = run_frame(
            &ctx,
            &mut app,
            screen,
            1.0,
            vec![
                egui::Event::PointerMoved(sidebar_center),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -80.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                    source: egui::MouseWheelSource::Unknown,
                },
            ],
        );
    }
    let (shapes, _) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    let last_swatch = shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == last_c32
                    && (r.rect.width() - 18.0).abs() < 0.5
                    && (r.rect.height() - 18.0).abs() < 0.5
                    && r.rect.max.x <= SIDEBAR_WIDTH
                    && c.clip_rect.contains(r.rect.center()) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .next_back()
        .expect("last palette swatch should scroll into view at 360 pt height");
    assert!(
        last_swatch.center().y <= 360.0,
        "last palette swatch {last_swatch:?} still clipped below 360 pt"
    );

    let _ = run_frame(&ctx, &mut app, screen, 1.0, click_at(last_swatch.center()));
    assert_ne!(last_swatch_color, initial_primary);
    assert_eq!(
        app.state.primary_color, last_swatch_color,
        "clicking scrolled last palette swatch should set primary_color"
    );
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
    let _ = run_frame(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::Escape));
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
                egui::Shape::Mesh(m) => Some(
                    m.vertices
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|q| q.iter().all(|v| v.color == ds.viewport))
                        .map(|q| egui::Rect::from_points(&[q[0].pos, q[1].pos, q[2].pos, q[3].pos]))
                        .filter(|r| card_rect.expand(6.0).contains_rect(*r))
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!dot_cells.is_empty(), "expected dot cells at {ppp} ppp");
        for cell in dot_cells {
            assert!(
                cell.width() > 0.0 && cell.height() > 0.0,
                "degenerate zero-area dot cell {cell:?} at {ppp} ppp"
            );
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
fn pixel_1px_preserves_size_and_status_bar_formats_non_round_tips() {
    let ctx = egui::Context::default();
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    app.state.tool = Tool::Pencil;
    app.state.set_brush_size(9);
    assert!(app.state.status_bar_summary().contains("Pencil (9 px)"));

    app.state.set_brush_tip(BrushTip::Pixel1px);
    assert_eq!(app.state.style.size, 9);
    assert_eq!(app.state.style.effective_stamp_size(), 1);
    assert!(
        app.state
            .status_bar_summary()
            .contains("Pencil (1 px · 1PX)")
    );

    app.state.set_brush_tip(BrushTip::Square);
    assert_eq!(app.state.style.size, 9);
    assert!(
        app.state
            .status_bar_summary()
            .contains("Pencil (9 px · SQR)")
    );

    app.state.set_brush_tip(BrushTip::Round);
    assert!(app.state.status_bar_summary().contains("Pencil (9 px)"));

    // Shape tools omit freehand tip code even when a non-round tip is stored.
    app.state.set_brush_tip(BrushTip::Dither);
    app.state.tool = Tool::Rect;
    assert!(app.state.status_bar_summary().contains("Rect (9 px)"));
}

#[test]
fn slim_rail_brush_tip_cards_switch_tip_paint_stroke_and_show_focus_ring() {
    use crate::state::PointerButton;

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::SlimRailTopStrip);
    app.state.tool = Tool::Pencil;
    app.state.set_brush_size(5);
    app.state.preferences.large_targets = true;
    app.state.preferences.readable_sans_font = true;
    app.state.preferences.strong_focus_and_reduced_flash = true;

    let (_, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
    let tree = tree.expect("accesskit tree");
    let (_, dmd_rect, _) = find_a11y_node(&tree, "Diamond brush tip").expect("diamond card");
    assert!(
        dmd_rect.width() >= 28.0 && dmd_rect.height() >= 28.0,
        "diamond card below 28x28 pt: {dmd_rect:?}"
    );
    let _ = run_frame(&ctx, &mut app, screen, 1.0, click_at(dmd_rect.center()));
    assert_eq!(app.state.brush_tip(), BrushTip::Diamond);

    // Tab forward until keyboard focus lands on the Diamond card and verify 2pt outer focus ring.
    let palette = theme::active_palette(&ctx);
    let mut saw_focus_ring = false;
    for _ in 0..80 {
        let (focus_shapes, _) = run_frame(&ctx, &mut app, screen, 1.0, key_tap(egui::Key::Tab));
        if focus_shapes.iter().any(|c| {
            matches!(
                &c.shape,
                egui::Shape::Rect(r)
                    if r.stroke_kind == egui::StrokeKind::Outside
                        && r.stroke.color == palette.spark
                        && (r.stroke.width - theme::FOCUS_RING_WIDTH).abs() < f32::EPSILON
                        && (r.rect.min - dmd_rect.min).length() < 0.5
                        && (r.rect.max - dmd_rect.max).length() < 0.5
            )
        }) {
            saw_focus_ring = true;
            break;
        }
    }
    assert!(
        saw_focus_ring,
        "expected 2pt focus ring on focused tip card"
    );

    // Painting with Diamond renders exact Diamond stamp pixels.
    let canvas = Canvas::new(24, 24, Color::WHITE).expect("test canvas");
    let mut expected = canvas.clone();
    expected.draw_brush_stamp_styled(
        Point::new(12, 12),
        Color::BLACK,
        StrokeStyle::new(5, false).with_tip(BrushTip::Diamond),
    );
    app.state.canvas = canvas;
    app.state
        .begin_stroke(Point::new(12, 12), PointerButton::Primary);
    app.state.end_stroke();
    assert_eq!(app.state.canvas.as_rgba(), expected.as_rgba());

    // Shape tool outline stays circular even with Square active.
    app.state.set_brush_tip(BrushTip::Square);
    app.state.tool = Tool::Rect;
    let mut shape_expected = Canvas::new(24, 24, Color::WHITE).expect("shape canvas");
    shape_expected.draw_rect(
        Point::new(4, 4),
        Point::new(19, 19),
        Color::BLACK,
        StrokeStyle::new(5, false),
    );
    app.state.canvas = Canvas::new(24, 24, Color::WHITE).expect("shape canvas");
    app.state
        .begin_stroke(Point::new(4, 4), PointerButton::Primary);
    app.state.continue_stroke(Point::new(19, 19));
    app.state.end_stroke();
    assert_eq!(app.state.canvas.as_rgba(), shape_expected.as_rgba());
}

#[test]
fn brush_tip_and_dot_icons_emit_visible_non_degenerate_meshes() {
    for layout in [
        WorkspaceLayout::ContextualSidebar,
        WorkspaceLayout::SlimRailTopStrip,
    ] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
        let mut app = new_isolated_app(&ctx, layout);
        app.state.tool = Tool::Pencil;
        app.state.set_brush_tip(BrushTip::Dither);
        app.state.set_brush_size(32);
        let _ = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
        let (shapes, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
        let tree = tree.expect("accesskit tree");
        let palette = theme::active_palette(&ctx);

        let check_card = |label: &str, selected: bool, expect_above_label: bool| {
            let (_, card_rect, _) = find_a11y_node(&tree, label).expect("card node");
            let tile_fill = if selected {
                palette.accent_coral
            } else {
                palette.ground
            };
            let icon_color = if selected {
                palette.text_inverse
            } else {
                palette.text
            };
            let bg_idx = shapes
                .iter()
                .position(|c| {
                    matches!(
                        &c.shape,
                        egui::Shape::Rect(r)
                            if r.fill == tile_fill
                                && (r.rect.min - card_rect.min).length() < 0.5
                                && (r.rect.max - card_rect.max).length() < 0.5
                    )
                })
                .expect("tile background rect");

            let icon_entry = shapes.iter().enumerate().skip(bg_idx + 1).find(|(_, c)| {
                matches!(
                    &c.shape,
                    egui::Shape::Mesh(m)
                        if !m.vertices.is_empty()
                            && m.vertices.iter().all(|v| {
                                v.color == icon_color && card_rect.expand(0.5).contains(v.pos)
                            })
                )
            });
            let (icon_idx, icon_clipped) = icon_entry
                .unwrap_or_else(|| panic!("missing visible icon mesh for '{label}' in {layout:?}"));
            assert!(icon_idx > bg_idx);
            let prims = ctx.tessellate(vec![icon_clipped.clone()], 1.0);
            let mut bbox = egui::Rect::NOTHING;
            let mut tris = 0_usize;
            for p in &prims {
                if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
                    tris += m.indices.len() / 3;
                    for v in &m.vertices {
                        assert_eq!(v.color.a(), 255);
                        bbox.extend_with(v.pos);
                    }
                }
            }
            assert!(tris >= 2, "expected non-empty triangles for '{label}'");
            assert!(
                bbox.width() >= 2.0 && bbox.height() >= 2.0,
                "degenerate icon bbox {bbox:?} for '{label}' in {layout:?}"
            );
            assert!(
                icon_clipped.clip_rect.contains_rect(bbox),
                "icon bbox {bbox:?} clipped by {:?} for '{label}'",
                icon_clipped.clip_rect
            );
            if expect_above_label {
                assert!(
                    bbox.max.y <= card_rect.center().y + 2.0,
                    "tip icon {bbox:?} should sit in upper half of {card_rect:?} for '{label}'"
                );
            }
        };

        for (label, selected) in [
            ("Round brush tip", false),
            ("Square brush tip", false),
            ("Pixel 1px brush tip", false),
            ("Diamond brush tip", false),
            ("Dither brush tip", true),
        ] {
            check_card(label, selected, true);
        }
        for preset in [1_u16, 2, 4, 8, 16, 32] {
            check_card(&preset.to_string(), preset == 32, false);
        }
    }
}

#[test]
fn stamp_preview_pixel_1px_and_dither_emit_visible_meshes_and_skip_odd_undo() {
    use crate::state::PointerButton;

    let active_fg = Color::rgb(0x12, 0x34, 0x56);
    let active_c32 = egui::Color32::from_rgb(0x12, 0x34, 0x56);
    for layout in [
        WorkspaceLayout::ContextualSidebar,
        WorkspaceLayout::SlimRailTopStrip,
    ] {
        for (tip, size, label) in [
            (BrushTip::Pixel1px, 9_u16, "Stamp preview 1 px · Pixel 1px"),
            (BrushTip::Dither, 1_u16, "Stamp preview 1 px · Dither"),
            (BrushTip::Dither, 5_u16, "Stamp preview 5 px · Dither"),
        ] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
            let mut app = new_isolated_app(&ctx, layout);
            let checker_id = app.checker_texture(&ctx).id();
            app.state.tool = Tool::Pencil;
            app.state.set_primary_color(active_fg);
            app.state.set_brush_size(size);
            app.state.set_brush_tip(tip);
            let _ = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
            let (shapes, tree) = run_frame(&ctx, &mut app, screen, 1.0, vec![]);
            let tree = tree.expect("accesskit tree");
            let (_, preview_rect, _) = find_a11y_node(&tree, label).expect("preview node");
            let fg_mesh = shapes
                .iter()
                .find(|c| {
                    matches!(
                        &c.shape,
                        egui::Shape::Mesh(m)
                            if m.texture_id != checker_id
                                && !m.vertices.is_empty()
                                && m.vertices.iter().all(|v| {
                                    v.color == active_c32
                                        && preview_rect.expand(0.5).contains(v.pos)
                                })
                    )
                })
                .unwrap_or_else(|| {
                    panic!("missing stamp preview mesh for {tip:?} size={size} in {layout:?}")
                });
            let prims = ctx.tessellate(vec![fg_mesh.clone()], 1.0);
            let mut bbox = egui::Rect::NOTHING;
            let mut tris = 0_usize;
            for p in &prims {
                if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
                    tris += m.indices.len() / 3;
                    for v in &m.vertices {
                        assert_eq!(v.color.a(), 255);
                        bbox.extend_with(v.pos);
                    }
                }
            }
            assert!(tris >= 2, "expected triangles for {tip:?} size={size}");
            assert!(
                bbox.width() >= 1.0 && bbox.height() >= 1.0,
                "degenerate preview bbox {bbox:?} for {tip:?} size={size} in {layout:?}"
            );
            assert!(
                fg_mesh.clip_rect.contains_rect(bbox),
                "preview bbox {bbox:?} clipped by {:?} for {tip:?} size={size}",
                fg_mesh.clip_rect
            );
        }
    }

    // Odd-parity size-1 Dither stamp records zero undo history and leaves canvas clean.
    let ctx = egui::Context::default();
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    app.state.canvas = Canvas::new(16, 16, Color::WHITE).expect("test canvas");
    app.state.tool = Tool::Pencil;
    app.state.set_brush_size(1);
    app.state.set_brush_tip(BrushTip::Dither);
    let undo_before = app.state.history.undo_len();
    app.state
        .begin_stroke(Point::new(1, 0), PointerButton::Primary);
    app.state.end_stroke();
    assert!(!app.state.canvas.is_dirty());
    assert_eq!(app.state.history.undo_len(), undo_before);
}

#[test]
fn brush_tip_cards_contain_round_and_diamond_cells_at_quarter_dpi() {
    for layout in [
        WorkspaceLayout::ContextualSidebar,
        WorkspaceLayout::SlimRailTopStrip,
    ] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
        let mut app = new_isolated_app(&ctx, layout);
        app.state.tool = Tool::Pencil;
        app.state.set_brush_tip(BrushTip::Round);
        let _ = run_frame(&ctx, &mut app, screen, 0.25, vec![]);
        let (shapes, tree) = run_frame(&ctx, &mut app, screen, 0.25, vec![]);
        let tree = tree.expect("accesskit tree");
        let palette = theme::active_palette(&ctx);

        for (label, icon_color) in [
            ("Round brush tip", palette.text_inverse),
            ("Diamond brush tip", palette.text),
        ] {
            let (_, card_rect, _) = find_a11y_node(&tree, label).expect("tip card node");
            let mesh_found = shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Mesh(m)
                    if !m.vertices.is_empty()
                        && m.vertices.iter().all(|v| v.color == icon_color)
                        && card_rect.contains(m.calc_bounds().center()) =>
                {
                    Some(m)
                }
                _ => None,
            });
            let mesh = mesh_found
                .unwrap_or_else(|| panic!("missing mesh for '{label}' at 0.25 ppp in {layout:?}"));
            for q in mesh.vertices.as_chunks::<4>().0 {
                let cell = egui::Rect::from_points(&[q[0].pos, q[1].pos, q[2].pos, q[3].pos]);
                assert!(
                    card_rect.expand(0.1).contains_rect(cell),
                    "'{label}' cell {cell:?} escapes card {card_rect:?} at 0.25 ppp in {layout:?}"
                );
            }
        }
    }
}

#[test]
fn stamp_preview_half_dpi_aligns_cells_eraser_outline_and_overflow() {
    let active_fg = Color::rgb(0x12, 0x34, 0x56);
    let active_c32 = egui::Color32::from_rgb(0x12, 0x34, 0x56);
    let ppp = 0.5_f32;
    let expected_cell = 1.0 / ppp; // 2.0 logical pt == 1 physical pixel at 0.5x

    for layout in [
        WorkspaceLayout::ContextualSidebar,
        WorkspaceLayout::SlimRailTopStrip,
    ] {
        for (tool, size, label) in [
            (Tool::Pencil, 1_u16, "Stamp preview 1 px · Dither"),
            (Tool::Pencil, 5_u16, "Stamp preview 5 px · Dither"),
            (Tool::Eraser, 5_u16, "Stamp preview 5 px · Dither"),
        ] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
            let mut app = new_isolated_app(&ctx, layout);
            let checker_id = app.checker_texture(&ctx).id();
            app.state.tool = tool;
            app.state.set_primary_color(active_fg);
            app.state.set_secondary_color(active_fg);
            app.state.set_brush_size(size);
            app.state.set_brush_tip(BrushTip::Dither);
            let _ = run_frame(&ctx, &mut app, screen, ppp, vec![]);
            let (shapes, tree) = run_frame(&ctx, &mut app, screen, ppp, vec![]);
            let tree = tree.expect("accesskit tree");
            let palette = theme::active_palette(&ctx);
            let (_, preview_rect, _) = find_a11y_node(&tree, label).expect("preview node");
            let fg_mesh = shapes
                .iter()
                .find(|c| {
                    matches!(
                        &c.shape,
                        egui::Shape::Mesh(m)
                            if m.texture_id != checker_id
                                && !m.vertices.is_empty()
                                && m.vertices.iter().all(|v| {
                                    v.color == active_c32
                                        && preview_rect.expand(0.5).contains(v.pos)
                                })
                    )
                })
                .expect("0.5x stamp preview mesh");
            let egui::Shape::Mesh(mesh) = &fg_mesh.shape else {
                unreachable!();
            };
            for q in mesh.vertices.as_chunks::<4>().0 {
                let cell = egui::Rect::from_points(&[q[0].pos, q[1].pos, q[2].pos, q[3].pos]);
                assert!(cell.width() >= expected_cell - 1e-3);
                assert!((cell.height() - expected_cell).abs() < 1e-3);
                let px = cell.min.x * ppp;
                let py = cell.min.y * ppp;
                assert!(
                    (px - px.round()).abs() < 1e-3 && (py - py.round()).abs() < 1e-3,
                    "unaligned 0.5x preview cell {cell:?} in {layout:?}"
                );
            }
            let prims = ctx.tessellate(vec![fg_mesh.clone()], ppp);
            let mut bbox = egui::Rect::NOTHING;
            let mut tris = 0_usize;
            for p in &prims {
                if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
                    tris += m.indices.len() / 3;
                    for v in &m.vertices {
                        bbox.extend_with(v.pos);
                    }
                }
            }
            assert!(tris >= 2);
            assert!(fg_mesh.clip_rect.contains_rect(bbox));
            if tool == Tool::Eraser {
                let expected_side = f32::from(size) * expected_cell;
                let has_outline = shapes.iter().any(|c| {
                    matches!(
                        &c.shape,
                        egui::Shape::Rect(r)
                            if r.stroke.color == palette.border_violet
                                && (r.rect.width() - expected_side).abs() < 0.2
                                && (r.rect.height() - expected_side).abs() < 0.2
                                && preview_rect.contains_rect(r.rect)
                    )
                });
                assert!(
                    has_outline,
                    "expected eraser outline {expected_side}x{expected_side} at 0.5x in {layout:?}"
                );
            }
        }
    }
}

#[test]
fn stamp_preview_half_dpi_shows_overflow_tick() {
    let ppp = 0.5_f32;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    for layout in [
        WorkspaceLayout::ContextualSidebar,
        WorkspaceLayout::SlimRailTopStrip,
    ] {
        // Size 32 at 0.5x has grid_side = 64 pt > inner preview, so spark overflow tick shows.
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = new_isolated_app(&ctx, layout);
        app.state.tool = Tool::Pencil;
        app.state.set_brush_size(32);
        app.state.set_brush_tip(BrushTip::Dither);
        let _ = run_frame(&ctx, &mut app, screen, ppp, vec![]);
        let (shapes, tree) = run_frame(&ctx, &mut app, screen, ppp, vec![]);
        let tree = tree.expect("accesskit tree");
        let palette = theme::active_palette(&ctx);
        let (_, preview_rect, _) =
            find_a11y_node(&tree, "Stamp preview 32 px · Dither (overflow)").expect("overflow");
        let has_tick = shapes.iter().any(|c| {
            let egui::Shape::Mesh(m) = &c.shape else {
                return false;
            };
            m.vertices.as_chunks::<4>().0.iter().any(|q| {
                let rect = egui::Rect::from_points(&[q[0].pos, q[1].pos, q[2].pos, q[3].pos]);
                q.iter().all(|v| v.color == palette.spark)
                    && (rect.width() - 4.0).abs() < 0.2
                    && (rect.height() - 4.0).abs() < 0.2
                    && preview_rect.contains_rect(rect)
            })
        });
        assert!(has_tick, "expected overflow tick at 0.5x in {layout:?}");
    }
}

#[test]
fn stamp_preview_preserves_1to1_at_1_5_dpi() {
    let active_fg = Color::rgb(0x12, 0x34, 0x56);
    let active_c32 = egui::Color32::from_rgb(0x12, 0x34, 0x56);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));

    // At 1.5 ppp, a 20 px Square stays 20x20 logical pt with no false overflow tick.
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    let checker_id = app.checker_texture(&ctx).id();
    app.state.tool = Tool::Pencil;
    app.state.set_primary_color(active_fg);
    app.state.set_brush_size(20);
    app.state.set_brush_tip(BrushTip::Square);
    let _ = run_frame(&ctx, &mut app, screen, 1.5, vec![]);
    let (shapes, tree) = run_frame(&ctx, &mut app, screen, 1.5, vec![]);
    let tree = tree.expect("accesskit tree");
    let palette = theme::active_palette(&ctx);
    let (_, preview_rect, _) =
        find_a11y_node(&tree, "Stamp preview 20 px · Square").expect("no-overflow 20px preview");
    let fg_mesh = shapes
        .iter()
        .find(|c| {
            matches!(
                &c.shape,
                egui::Shape::Mesh(m)
                    if m.texture_id != checker_id
                        && !m.vertices.is_empty()
                        && m.vertices.iter().all(|v| {
                            v.color == active_c32 && preview_rect.expand(0.5).contains(v.pos)
                        })
            )
        })
        .expect("20px Square preview mesh at 1.5x");
    let prims = ctx.tessellate(vec![fg_mesh.clone()], 1.5);
    let mut bbox = egui::Rect::NOTHING;
    let mut tris = 0_usize;
    for p in &prims {
        if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
            tris += m.indices.len() / 3;
            for v in &m.vertices {
                bbox.extend_with(v.pos);
            }
        }
    }
    assert!(tris >= 2);
    assert!((bbox.width() - 20.0).abs() < 0.2 && (bbox.height() - 20.0).abs() < 0.2);
    let has_false_tick = shapes.iter().any(|c| {
        matches!(
            &c.shape,
            egui::Shape::Mesh(m)
                if m.texture_id != checker_id
                    && !m.vertices.is_empty()
                    && m.vertices.iter().all(|v| {
                        v.color == palette.spark && preview_rect.contains(v.pos)
                    })
        )
    });
    assert!(!has_false_tick, "unexpected overflow tick at 1.5x");
}

#[test]
fn stamp_preview_overflow_tick_renders_at_quarter_dpi() {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    // At 0.25 ppp, a 16 px Square overflows and its 4x4 pt (1x1 px) tick must tessellate non-empty.
    for layout in [
        WorkspaceLayout::ContextualSidebar,
        WorkspaceLayout::SlimRailTopStrip,
    ] {
        let qctx = egui::Context::default();
        qctx.enable_accesskit();
        let mut qapp = new_isolated_app(&qctx, layout);
        let qchecker = qapp.checker_texture(&qctx).id();
        qapp.state.tool = Tool::Pencil;
        qapp.state.set_brush_size(16);
        qapp.state.set_brush_tip(BrushTip::Square);
        let _ = run_frame(&qctx, &mut qapp, screen, 0.25, vec![]);
        let (qshapes, qtree) = run_frame(&qctx, &mut qapp, screen, 0.25, vec![]);
        let qtree = qtree.expect("accesskit tree");
        let qpal = theme::active_palette(&qctx);
        let (_, qrect, _) = find_a11y_node(&qtree, "Stamp preview 16 px · Square (overflow)")
            .expect("0.25x overflow preview");
        let tick = qshapes
            .iter()
            .find(|c| {
                matches!(
                    &c.shape,
                    egui::Shape::Mesh(m)
                        if m.texture_id != qchecker
                            && !m.vertices.is_empty()
                            && m.vertices.iter().all(|v| {
                                v.color == qpal.spark && qrect.expand(0.5).contains(v.pos)
                            })
                )
            })
            .unwrap_or_else(|| panic!("missing spark tick mesh at 0.25x in {layout:?}"));
        let qprims = qctx.tessellate(vec![tick.clone()], 0.25);
        let mut qtris = 0_usize;
        let mut qbbox = egui::Rect::NOTHING;
        for p in &qprims {
            if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
                qtris += m.indices.len() / 3;
                for v in &m.vertices {
                    qbbox.extend_with(v.pos);
                }
            }
        }
        assert!(qtris >= 2 && qbbox.width() >= 3.5 && qbbox.height() >= 3.5);
    }
}

#[test]
fn stamp_preview_32px_square_fits_inside_scissor_at_1_05_dpi() {
    let fg = Color::rgb(0x12, 0x34, 0x56);
    let fg_c32 = egui::Color32::from_rgb(0x12, 0x34, 0x56);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    let checker_id = app.checker_texture(&ctx).id();
    app.state.tool = Tool::Pencil;
    app.state.set_primary_color(fg);
    app.state.set_brush_size(32);
    app.state.set_brush_tip(BrushTip::Square);
    let _ = run_frame(&ctx, &mut app, screen, 1.05, vec![]);
    let (shapes, tree) = run_frame(&ctx, &mut app, screen, 1.05, vec![]);
    let tree = tree.expect("accesskit tree");
    let _ = find_a11y_node(&tree, "Stamp preview 32 px · Square").expect("no-overflow 32px");
    let fg_mesh = shapes
        .iter()
        .find(|c| {
            matches!(
                &c.shape,
                egui::Shape::Mesh(m)
                    if m.texture_id != checker_id
                        && !m.vertices.is_empty()
                        && m.vertices.iter().all(|v| v.color == fg_c32)
            )
        })
        .expect("32px Square mesh at 1.05x");
    let bbox = fg_mesh.shape.visual_bounding_rect();
    assert!((bbox.width() - 32.0).abs() < 1e-3 && (bbox.height() - 32.0).abs() < 1e-3);
    assert!(
        fg_mesh.clip_rect.expand(1e-3).contains_rect(bbox),
        "stamp {bbox:?} clipped by {:?} at 1.05 ppp",
        fg_mesh.clip_rect
    );
}

#[test]
fn empty_dither_stroke_leaves_texture_clean_until_paintable_segment() {
    use crate::state::PointerButton;

    let ctx = egui::Context::default();
    let mut app = new_isolated_app(&ctx, WorkspaceLayout::ContextualSidebar);
    app.state.canvas = Canvas::new(16, 16, Color::WHITE).expect("test canvas");
    app.state.tool = Tool::Pencil;
    app.state.set_brush_size(1);
    app.state.set_brush_tip(BrushTip::Dither);
    app.state.texture_dirty = false;
    let undo_before = app.state.history.undo_len();

    // All odd-parity points: click (1, 0), drag through (2, 1) and (3, 2).
    app.state
        .begin_stroke(Point::new(1, 0), PointerButton::Primary);
    assert!(!app.state.texture_dirty);
    assert!(!app.state.canvas.is_dirty());
    assert_eq!(app.state.history.undo_len(), undo_before);

    app.state.continue_stroke(Point::new(2, 1));
    app.state.continue_stroke(Point::new(3, 2));
    assert!(!app.state.texture_dirty);
    assert!(!app.state.canvas.is_dirty());
    assert_eq!(app.state.history.undo_len(), undo_before);

    // Continue to even-parity (4, 2): delayed undo entry + texture_dirty now fire.
    app.state.continue_stroke(Point::new(4, 2));
    app.state.end_stroke();
    assert!(app.state.texture_dirty);
    assert!(app.state.canvas.is_dirty());
    assert_eq!(app.state.canvas.get_pixel(4, 2), Some(Color::BLACK));
    assert_eq!(app.state.history.undo_len(), undo_before + 1);
}
