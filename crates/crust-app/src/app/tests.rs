use crust_core::{Color, Point, Tool};
use eframe::egui;

use super::{OpenModalKind, PaintApp, from_color32, to_color32};
use crate::state::{ActiveModal, ExitAction, PendingAction, PointerButton};

fn key_press(key: egui::Key, ctrl: bool, shift: bool) -> egui::RawInput {
    let modifiers = egui::Modifiers {
        ctrl,
        command: ctrl,
        shift,
        ..Default::default()
    };
    egui::RawInput {
        events: vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            },
            // Release in the same frame so the next press is not an auto-repeat.
            egui::Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            },
        ],
        ..Default::default()
    }
}

fn run_frame(ctx: &egui::Context, app: &mut PaintApp, input: egui::RawInput) {
    let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
    output.textures_delta.clear();
}

#[test]
fn resize_handles_geometry_and_cursors() {
    use super::resize_handles::{
        RESIZE_HANDLE_HIT_SIZE, RESIZE_HANDLE_SIZE, handle_cursor, handle_hit_rect,
        handle_visual_rect,
    };
    use crate::state::ResizeHandle;

    let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(40.0, 30.0));
    assert_eq!(
        handle_cursor(ResizeHandle::Right),
        egui::CursorIcon::ResizeHorizontal
    );
    assert_eq!(
        handle_cursor(ResizeHandle::Bottom),
        egui::CursorIcon::ResizeVertical
    );
    assert_eq!(
        handle_cursor(ResizeHandle::BottomRight),
        egui::CursorIcon::ResizeNwSe
    );
    for handle in [
        ResizeHandle::Right,
        ResizeHandle::Bottom,
        ResizeHandle::BottomRight,
    ] {
        let vis = handle_visual_rect(rect, handle);
        let hit = handle_hit_rect(rect, handle);
        assert!((vis.width() - RESIZE_HANDLE_SIZE).abs() < f32::EPSILON);
        assert!((hit.width() - RESIZE_HANDLE_HIT_SIZE).abs() < f32::EPSILON);
    }
}

fn shapes_contain_spark_line(shapes: &[egui::epaint::ClippedShape]) -> bool {
    shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::LineSegment { stroke, .. } => stroke.color == crate::theme::SPARK,
        egui::Shape::Vec(inner) => inner.iter().any(|s| {
            matches!(
                s,
                egui::Shape::LineSegment { stroke, .. } if stroke.color == crate::theme::SPARK
            )
        }),
        _ => false,
    })
}

fn pointer_frame(screen: Option<egui::Rect>, events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: screen,
        events,
        ..Default::default()
    }
}

#[test]
fn resize_handles_drag_preview_commit_and_modal_inertness() {
    use super::resize_handles::handle_hit_rect;
    use crate::state::ResizeHandle;
    use crust_core::Canvas;

    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.canvas = Canvas::new(40, 30, Color::WHITE).unwrap();
    app.state.texture_dirty = true;
    let screen = Some(egui::Rect::from_min_size(
        egui::pos2(0.0, 0.0),
        egui::vec2(1024.0, 768.0),
    ));

    run_frame(&ctx, &mut app, pointer_frame(screen, Vec::new()));
    let rect = app.canvas_rect.expect("canvas_rect recorded");
    let start = handle_hit_rect(rect, ResizeHandle::BottomRight).center();
    let target = start + egui::vec2(20.0, 10.0);

    run_frame(
        &ctx,
        &mut app,
        pointer_frame(
            screen,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        ),
    );
    let mut mid_output = ctx.run_ui(
        pointer_frame(screen, vec![egui::Event::PointerMoved(target)]),
        |ui| app.render_ui(ui),
    );
    mid_output.textures_delta.clear();
    assert!(app.state.resize_drag.is_some());
    assert_eq!(
        (app.state.canvas.width(), app.state.canvas.height()),
        (40, 30)
    );
    assert_eq!(
        mid_output.platform_output.cursor_icon,
        egui::CursorIcon::ResizeNwSe
    );
    assert!(
        shapes_contain_spark_line(&mid_output.shapes),
        "expected dashed SPARK preview outline"
    );

    run_frame(
        &ctx,
        &mut app,
        pointer_frame(
            screen,
            vec![egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ),
    );
    assert!(app.state.resize_drag.is_none());
    assert!(app.state.canvas.width() > 40 && app.state.canvas.height() > 30);
    assert_eq!(app.state.history.undo_len(), 1);

    app.state.open_resize_modal();
    let hit = handle_hit_rect(app.canvas_rect.unwrap(), ResizeHandle::Right).center();
    run_frame(
        &ctx,
        &mut app,
        pointer_frame(
            screen,
            vec![
                egui::Event::PointerMoved(hit),
                egui::Event::PointerButton {
                    pos: hit,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerMoved(hit + egui::vec2(30.0, 0.0)),
            ],
        ),
    );
    assert!(app.state.resize_drag.is_none());
}

#[test]
fn color32_conversions_round_trip() {
    let opaque = Color::rgb(12, 34, 56);
    assert_eq!(from_color32(to_color32(opaque)), opaque);
    let semi = Color::rgba(200, 100, 50, 200);
    let round = from_color32(to_color32(semi));
    assert_eq!(round.a, 200);
}

#[test]
fn headless_render_frames_modals_and_shortcuts() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();

    // Frame 1: builds textures and renders all panels
    run_frame(&ctx, &mut app, egui::RawInput::default());
    assert!(!app.state.texture_dirty);
    assert!(app.texture.is_some());
    assert!(app.checker_texture.is_some());

    // Frame 2: dirty texture re-upload + title update + quit command
    app.state
        .begin_stroke(Point::new(2, 2), PointerButton::Primary);
    app.state.end_stroke();
    app.state.exit_action = ExitAction::Quit;
    run_frame(&ctx, &mut app, egui::RawInput::default());
    assert!(!app.state.texture_dirty);

    // Single-key tool & brush shortcuts
    for (key, expected) in [
        (egui::Key::E, Tool::Eraser),
        (egui::Key::G, Tool::Fill),
        (egui::Key::L, Tool::Line),
        (egui::Key::R, Tool::Rect),
        (egui::Key::O, Tool::Ellipse),
        (egui::Key::I, Tool::Eyedropper),
        (egui::Key::S, Tool::Select),
        (egui::Key::T, Tool::Text),
        (egui::Key::B, Tool::Pencil),
    ] {
        run_frame(&ctx, &mut app, key_press(key, false, false));
        assert_eq!(app.state.tool, expected);
    }
    run_frame(
        &ctx,
        &mut app,
        key_press(egui::Key::CloseBracket, false, false),
    );
    assert_eq!(app.state.style.size, 2);
    run_frame(
        &ctx,
        &mut app,
        key_press(egui::Key::OpenBracket, false, false),
    );
    assert_eq!(app.state.style.size, 1);

    // Ctrl shortcuts (zoom, undo/redo, modals)
    run_frame(&ctx, &mut app, key_press(egui::Key::Equals, true, false));
    assert!((app.state.zoom - 2.0).abs() < f32::EPSILON);
    run_frame(&ctx, &mut app, key_press(egui::Key::Minus, true, false));
    run_frame(&ctx, &mut app, key_press(egui::Key::Num0, true, false));
    run_frame(&ctx, &mut app, key_press(egui::Key::Z, true, false));
    run_frame(&ctx, &mut app, key_press(egui::Key::Y, true, false));
    run_frame(&ctx, &mut app, key_press(egui::Key::Z, true, true));
    run_frame(&ctx, &mut app, key_press(egui::Key::S, true, false));
    assert!(matches!(app.state.modal, ActiveModal::SaveAsPath { .. }));
    run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
    assert_eq!(app.state.modal, ActiveModal::None);

    for (key, shift) in [
        (egui::Key::S, true),
        (egui::Key::O, false),
        (egui::Key::N, false),
    ] {
        run_frame(&ctx, &mut app, key_press(key, true, shift));
        assert_ne!(app.state.modal, ActiveModal::None);
        run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
    }
}

#[test]
fn headless_viewport_pointer_drag() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    let screen = Some(egui::Rect::from_min_size(
        egui::pos2(0.0, 0.0),
        egui::vec2(1024.0, 768.0),
    ));
    let p1 = egui::pos2(260.0, 120.0);
    let p2 = egui::pos2(275.0, 135.0);
    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            screen_rect: screen,
            events: vec![
                egui::Event::PointerMoved(p1),
                egui::Event::PointerButton {
                    pos: p1,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
    );
    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            screen_rect: screen,
            events: vec![
                egui::Event::PointerMoved(p2),
                egui::Event::PointerButton {
                    pos: p2,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
    );
}

fn viewport_input(events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1024.0, 768.0),
        )),
        events,
        ..Default::default()
    }
}

fn begin_non_square_shift_rect_drag() -> (egui::Context, PaintApp, egui::Pos2) {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.set_tool(Tool::Rect);
    let shift = egui::Modifiers::SHIFT;
    let p1 = egui::pos2(260.0, 120.0);
    let p2 = egui::pos2(270.0, 124.0);
    let p3 = egui::pos2(300.0, 134.0);
    run_frame(
        &ctx,
        &mut app,
        viewport_input(vec![
            egui::Event::ModifiersChanged(shift),
            egui::Event::PointerMoved(p1),
        ]),
    );
    run_frame(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerButton {
            pos: p1,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: shift,
        }]),
    );
    run_frame(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerMoved(p2)]),
    );
    run_frame(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerMoved(p3)]),
    );
    assert!(app.state.constrain_shapes);
    assert!(!app.state.canvas.is_dirty());
    (ctx, app, p3)
}

fn black_pixel_bounds(canvas: &crust_core::Canvas) -> (i32, i32, i32, i32) {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in 0..i32::try_from(canvas.height()).unwrap() {
        for x in 0..i32::try_from(canvas.width()).unwrap() {
            if canvas.get_pixel(x, y) == Some(Color::BLACK) {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    (min_x, min_y, max_x, max_y)
}

#[test]
fn headless_viewport_shift_drag_commits_a_square() {
    let (ctx, mut app, p3) = begin_non_square_shift_rect_drag();
    run_frame(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerButton {
            pos: p3,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::SHIFT,
        }]),
    );

    let (min_x, min_y, max_x, max_y) = black_pixel_bounds(&app.state.canvas);
    assert!(app.state.canvas.is_dirty());
    assert!(max_x - min_x >= 10, "rect too small: {min_x}..{max_x}");
    assert_eq!(max_x - min_x, max_y - min_y);

    run_frame(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]),
    );
    assert!(!app.state.constrain_shapes);
}

#[test]
fn headless_shift_released_after_mouseup_commits_square() {
    let (ctx, mut app, p3) = begin_non_square_shift_rect_drag();
    run_frame(
        &ctx,
        &mut app,
        viewport_input(vec![
            egui::Event::PointerButton {
                pos: p3,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::SHIFT,
            },
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
        ]),
    );

    let (min_x, min_y, max_x, max_y) = black_pixel_bounds(&app.state.canvas);
    assert!(app.state.canvas.is_dirty());
    assert!(max_x - min_x >= 10, "rect too small: {min_x}..{max_x}");
    assert_eq!(max_x - min_x, max_y - min_y);
    assert!(!app.state.constrain_shapes);
}

#[test]
fn headless_shift_released_before_mouseup_commits_unconstrained() {
    let (ctx, mut app, p3) = begin_non_square_shift_rect_drag();
    run_frame(
        &ctx,
        &mut app,
        viewport_input(vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::PointerButton {
                pos: p3,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]),
    );

    let (min_x, min_y, max_x, max_y) = black_pixel_bounds(&app.state.canvas);
    assert!(app.state.canvas.is_dirty());
    assert!(max_x - min_x > max_y - min_y);
    assert!(!app.state.constrain_shapes);
}

#[test]
fn headless_render_modals_confirm_and_cancel() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();

    app.state.modal = ActiveModal::NewCanvas {
        width_text: "16".to_owned(),
        height_text: "16".to_owned(),
        error: Some("test err".to_owned()),
    };
    run_frame(&ctx, &mut app, egui::RawInput::default());
    run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
    assert_eq!(app.state.modal, ActiveModal::None);
    assert_eq!(app.state.canvas.width(), 16);

    app.state.modal = ActiveModal::ResizeCanvas {
        width_text: "20".to_owned(),
        height_text: "20".to_owned(),
        mode: crust_core::ResizeMode::Crop,
        lock_aspect: false,
        aspect_ratio: 1.0,
        error: Some("resize err".to_owned()),
    };
    run_frame(&ctx, &mut app, egui::RawInput::default());
    run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
    assert_eq!(app.state.canvas.width(), 20);

    app.state.modal = ActiveModal::OpenPath {
        path_text: "/nonexistent_crust_test.png".to_owned(),
        error: Some("err".to_owned()),
    };
    run_frame(&ctx, &mut app, egui::RawInput::default());
    run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
    assert!(matches!(
        app.state.modal,
        ActiveModal::OpenPath { error: Some(_), .. }
    ));
    run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
    assert_eq!(app.state.modal, ActiveModal::None);

    app.state.modal = ActiveModal::SaveAsPath {
        path_text: String::new(),
        error: Some("err".to_owned()),
    };
    run_frame(&ctx, &mut app, egui::RawInput::default());
    run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
    assert!(matches!(
        app.state.modal,
        ActiveModal::SaveAsPath { error: Some(_), .. }
    ));
    run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
    assert_eq!(app.state.modal, ActiveModal::None);
}

#[test]
fn headless_render_active_selection_and_shortcuts() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    assert!(app.state.canvas.set_pixel(2, 2, Color::RED));
    assert!(app.state.canvas.set_pixel(3, 3, Color::BLUE));

    // Select via S shortcut and create selection
    run_frame(&ctx, &mut app, key_press(egui::Key::S, false, false));
    assert_eq!(app.state.tool, Tool::Select);
    app.state
        .begin_stroke(Point::new(2, 2), PointerButton::Primary);
    app.state.continue_stroke(Point::new(3, 3));
    // Frame while marquee drag is active renders dashed outline
    run_frame(&ctx, &mut app, egui::RawInput::default());
    app.state.end_stroke();
    assert!(app.state.selection.is_some());

    // Copy (Ctrl+C), Paste (Ctrl+V), Enter commit, Cut (Ctrl+X), Delete
    run_frame(&ctx, &mut app, key_press(egui::Key::C, true, false));
    assert!(app.state.clipboard.is_some());
    run_frame(&ctx, &mut app, key_press(egui::Key::V, true, false));
    assert!(app.state.selection.as_ref().unwrap().floating.is_some());
    // Render frame with floating selection preview and dashed overlay
    run_frame(&ctx, &mut app, egui::RawInput::default());
    run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
    assert!(app.state.selection.is_none());
    assert_eq!(app.state.canvas.get_pixel(0, 0), Some(Color::RED));

    app.state
        .begin_stroke(Point::new(0, 0), PointerButton::Primary);
    app.state.continue_stroke(Point::new(1, 1));
    app.state.end_stroke();
    run_frame(&ctx, &mut app, key_press(egui::Key::X, true, false));
    assert!(app.state.selection.is_none());

    app.state
        .begin_stroke(Point::new(2, 2), PointerButton::Primary);
    app.state.continue_stroke(Point::new(3, 3));
    app.state.end_stroke();
    run_frame(&ctx, &mut app, key_press(egui::Key::Delete, false, false));
    assert!(app.state.selection.is_none());
}

#[test]
fn headless_forge_theme_is_applied() {
    let ds = crate::theme::ThemePalette::dawn_signalis();
    let ctx = egui::Context::default();
    let mut app =
        PaintApp::from_loaded_preferences(&ctx, crate::preferences::UserPreferences::default());
    assert_eq!(
        crate::theme::applied_theme(&ctx),
        Some(crate::preferences::UiTheme::DawnSignalis)
    );
    run_frame(&ctx, &mut app, egui::RawInput::default());

    let style = ctx.global_style();
    assert!(style.visuals.dark_mode);
    assert_eq!(style.visuals.panel_fill, ds.ground);
    assert_eq!(style.visuals.window_fill, ds.panel);
    assert_eq!(style.visuals.extreme_bg_color, ds.viewport);
    assert_eq!(style.visuals.selection.bg_fill, ds.accent_coral);
    assert_eq!(style.visuals.window_corner_radius, egui::CornerRadius::ZERO);
    assert_eq!(style.visuals.window_shadow, egui::Shadow::NONE);
    assert_eq!(style.visuals.popup_shadow, egui::Shadow::NONE);
    assert!(style.animation_time.abs() < f32::EPSILON);

    let ctx_lazy = egui::Context::default();
    let mut lazy_app = PaintApp::new();
    assert_eq!(crate::theme::applied_theme(&ctx_lazy), None);
    run_frame(&ctx_lazy, &mut lazy_app, egui::RawInput::default());
    assert_eq!(
        crate::theme::applied_theme(&ctx_lazy),
        Some(crate::preferences::UiTheme::DawnSignalis)
    );
    assert_eq!(ctx_lazy.global_style().visuals.panel_fill, ds.ground);
}

fn close_request_input() -> egui::RawInput {
    let mut input = egui::RawInput::default();
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    input
}

fn run_frame_commands(
    ctx: &egui::Context,
    app: &mut PaintApp,
    input: egui::RawInput,
) -> Vec<egui::ViewportCommand> {
    let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
    output.textures_delta.clear();
    output
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|v| v.commands.clone())
        .unwrap_or_default()
}

#[test]
fn headless_viewport_close_interception_and_confirm_unsaved() {
    // Clean canvas allows close immediately without opening ConfirmUnsaved
    let clean_ctx = egui::Context::default();
    let mut clean_app = PaintApp::new();
    let clean_cmds = run_frame_commands(&clean_ctx, &mut clean_app, close_request_input());
    assert_eq!(clean_app.state.exit_action, ExitAction::Quit);
    assert_eq!(clean_app.state.modal, ActiveModal::None);
    assert!(clean_cmds.contains(&egui::ViewportCommand::Close));
    assert!(!clean_cmds.contains(&egui::ViewportCommand::CancelClose));

    // Dirty canvas cancels OS close and prompts ConfirmUnsaved { Quit }
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state
        .begin_stroke(Point::new(1, 1), PointerButton::Primary);
    app.state.end_stroke();
    assert!(app.state.canvas.is_dirty());

    let dirty_cmds = run_frame_commands(&ctx, &mut app, close_request_input());
    assert!(dirty_cmds.contains(&egui::ViewportCommand::CancelClose));
    assert!(!dirty_cmds.contains(&egui::ViewportCommand::Close));
    assert_eq!(app.state.exit_action, ExitAction::None);
    assert_eq!(
        app.state.modal,
        ActiveModal::ConfirmUnsaved {
            action: PendingAction::Quit
        }
    );
    assert_eq!(app.last_modal_kind, OpenModalKind::ConfirmUnsaved);

    // Escape cancels ConfirmUnsaved
    run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
    assert_eq!(app.state.modal, ActiveModal::None);
    assert_eq!(app.last_modal_kind, OpenModalKind::None);
    assert_eq!(app.state.exit_action, ExitAction::None);

    // Ctrl+N on dirty untitled canvas -> ConfirmUnsaved -> Enter -> SaveAsPath tracks variant
    run_frame(&ctx, &mut app, key_press(egui::Key::N, true, false));
    assert_eq!(
        app.state.modal,
        ActiveModal::ConfirmUnsaved {
            action: PendingAction::NewCanvas
        }
    );
    run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
    assert!(matches!(app.state.modal, ActiveModal::SaveAsPath { .. }));
    assert_eq!(app.state.pending_after_save, Some(PendingAction::NewCanvas));
    run_frame(&ctx, &mut app, egui::RawInput::default());
    assert_eq!(app.last_modal_kind, OpenModalKind::SaveAsPath);
}

fn grid_line_count(ctx: &egui::Context, app: &mut PaintApp) -> usize {
    let grid_color = crate::theme::active_palette(ctx).pixel_grid_color();
    let mut output = ctx.run_ui(viewport_input(Vec::new()), |ui| app.render_ui(ui));
    output.textures_delta.clear();
    output
        .shapes
        .iter()
        .filter(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::LineSegment { stroke, .. } if stroke.color == grid_color
            )
        })
        .count()
}

#[test]
fn headless_ctrl_g_toggles_the_grid_drawn_only_at_high_zoom() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.set_zoom(4.0);
    assert_eq!(grid_line_count(&ctx, &mut app), 0);

    run_frame(&ctx, &mut app, key_press(egui::Key::G, true, false));
    assert!(app.state.show_pixel_grid);
    assert_eq!(app.state.tool, Tool::Pencil);
    let canvas_before = app.state.canvas.as_rgba().to_vec();
    assert!(grid_line_count(&ctx, &mut app) > 0);
    assert_eq!(app.state.canvas.as_rgba(), canvas_before.as_slice());
    assert!(!app.state.canvas.is_dirty());

    app.state.set_zoom(2.0);
    assert_eq!(grid_line_count(&ctx, &mut app), 0);

    app.state.open_resize_modal();
    run_frame(&ctx, &mut app, key_press(egui::Key::G, true, false));
    assert!(app.state.show_pixel_grid);
    run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));

    run_frame(&ctx, &mut app, key_press(egui::Key::G, true, false));
    assert!(!app.state.show_pixel_grid);
    app.state.set_zoom(16.0);
    assert_eq!(grid_line_count(&ctx, &mut app), 0);
}

#[test]
fn headless_ctrl_g_with_early_ctrl_release_toggles_grid_without_selecting_fill() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    assert!(app.state.canvas.set_pixel(2, 2, Color::RED));
    run_frame(&ctx, &mut app, key_press(egui::Key::S, false, false));
    app.state
        .begin_stroke(Point::new(2, 2), PointerButton::Primary);
    app.state.continue_stroke(Point::new(2, 2));
    app.state.end_stroke();
    run_frame(&ctx, &mut app, key_press(egui::Key::C, true, false));
    run_frame(&ctx, &mut app, key_press(egui::Key::V, true, false));
    assert_eq!(app.state.tool, Tool::Select);
    assert!(app.state.selection.as_ref().unwrap().floating.is_some());

    let command_modifiers = egui::Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    let early_release_frame = egui::RawInput {
        events: vec![
            egui::Event::ModifiersChanged(command_modifiers),
            egui::Event::Key {
                key: egui::Key::G,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: command_modifiers,
            },
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
        ],
        ..Default::default()
    };
    run_frame(&ctx, &mut app, early_release_frame);

    assert!(app.state.show_pixel_grid);
    assert_eq!(app.state.tool, Tool::Select);
    assert!(app.state.selection.as_ref().unwrap().floating.is_some());
}

fn run_frame_shapes(
    ctx: &egui::Context,
    app: &mut PaintApp,
    input: egui::RawInput,
) -> Vec<egui::epaint::ClippedShape> {
    let mut output = ctx.run_ui(input, |ui| app.render_ui(ui));
    output.textures_delta.clear();
    output.shapes
}

fn walk_shapes(
    shape: &egui::Shape,
    highlight_rects: &mut Vec<egui::Rect>,
    texts: &mut Vec<(String, egui::Rect)>,
) {
    match shape {
        egui::Shape::Vec(items) => {
            for item in items {
                walk_shapes(item, highlight_rects, texts);
            }
        }
        egui::Shape::Rect(rect) => {
            let ds = crate::theme::ThemePalette::dawn_signalis();
            if rect.fill == ds.surface_hover
                && rect.stroke.color == ds.accent_lavender
                && rect.stroke.width > 0.0
            {
                highlight_rects.push(rect.rect);
            }
        }
        egui::Shape::Text(text) => {
            texts.push((
                text.galley.text().to_owned(),
                egui::Rect::from_min_size(text.pos, text.galley.size()),
            ));
        }
        _ => {}
    }
}

fn extract_highlights_and_texts(
    clipped: &[egui::epaint::ClippedShape],
) -> (Vec<egui::Rect>, Vec<(String, egui::Rect)>) {
    let mut highlight_rects = Vec::new();
    let mut texts = Vec::new();
    for entry in clipped {
        walk_shapes(&entry.shape, &mut highlight_rects, &mut texts);
    }
    (highlight_rects, texts)
}

/// Lays out one frame and returns the screen position of the `File` menu header.
fn file_menu_header_pos(ctx: &egui::Context, app: &mut PaintApp) -> egui::Pos2 {
    let shapes = run_frame_shapes(ctx, app, viewport_input(Vec::new()));
    let (_, texts) = extract_highlights_and_texts(&shapes);
    texts
        .iter()
        .find(|(label, _)| label == "File")
        .expect("missing File menu label")
        .1
        .center()
}

#[test]
fn headless_menu_hover_and_open_header_highlight_painted() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();

    // Initial frame to lay out top menu bar and locate the "File" header.
    let file_pos = file_menu_header_pos(&ctx, &mut app);

    // Hovering "File" highlights the header with SURFACE_HOVER + ACCENT_LAVENDER border.
    let hover_shapes = run_frame_shapes(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerMoved(file_pos)]),
    );
    let (hover_rects, _) = extract_highlights_and_texts(&hover_shapes);
    assert!(
        hover_rects.iter().any(|r| r.contains(file_pos)),
        "hovered File menu header was not painted with SURFACE_HOVER + ACCENT_LAVENDER"
    );

    // Clicking "File" opens the dropdown popup.
    run_frame_shapes(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerButton {
            pos: file_pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }]),
    );
    run_frame_shapes(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerButton {
            pos: file_pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]),
    );
    // Popup opens cleanly on the following frame after toggle.
    let open_shapes = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    let (_, open_texts) = extract_highlights_and_texts(&open_shapes);
    let text_center = |needle: &str| {
        open_texts
            .iter()
            .find(|(label, _)| label == needle)
            .unwrap_or_else(|| panic!("missing opened File dropdown text {needle}"))
            .1
            .center()
    };
    let new_item_pos = text_center("New...");
    assert!(text_center("Ctrl+N").x > new_item_pos.x);

    // Moving pointer onto "New..." keeps "File" header highlighted AND highlights the item.
    let item_hover_shapes = run_frame_shapes(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerMoved(new_item_pos)]),
    );
    let (item_hover_rects, _) = extract_highlights_and_texts(&item_hover_shapes);
    assert!(
        item_hover_rects.iter().any(|r| r.contains(file_pos)),
        "open File header lost highlight when pointer moved into dropdown"
    );
    assert!(
        item_hover_rects.iter().any(|r| r.contains(new_item_pos)),
        "hovered dropdown item did not render SURFACE_HOVER + ACCENT_LAVENDER border"
    );
}

#[derive(Debug)]
struct TestDroppedFile {
    path: std::path::PathBuf,
    bytes: Vec<u8>,
}

impl egui::DroppedFile for TestDroppedFile {
    fn path(&self) -> &std::path::Path {
        &self.path
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.bytes.clone())
    }
}

#[test]
fn headless_dropped_png_bytes_loads_into_app() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    let mut png_canvas = crust_core::Canvas::new(6, 4, Color::RED).unwrap();
    png_canvas.set_pixel(1, 1, Color::BLUE);
    let bytes = png_canvas.to_png_bytes().unwrap();

    let mut raw = viewport_input(Vec::new());
    raw.dropped_files.push(std::sync::Arc::new(TestDroppedFile {
        path: std::path::PathBuf::from("dropped_art.png"),
        bytes,
    }));
    run_frame_shapes(&ctx, &mut app, raw);

    assert_eq!(app.state.canvas.width(), 6);
    assert_eq!(app.state.canvas.height(), 4);
    assert_eq!(app.state.document_name(), "dropped_art.png");
    assert!(!app.state.canvas.is_dirty());
}

#[test]
fn headless_help_menu_and_about_modal_render_cleanly() {
    use crate::updates::UpdateCheckState;

    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    assert_eq!(app.state.update_check, UpdateCheckState::Idle);
    #[cfg(not(target_arch = "wasm32"))]
    assert!(app.update_rx.is_none());

    // Render resting frame and click "Help" menu header to verify menu items.
    let shapes = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    let (_, texts) = extract_highlights_and_texts(&shapes);
    let help_pos = texts
        .iter()
        .find(|(text, _)| text == "Help")
        .expect("missing Help top-level menu header")
        .1
        .center();
    run_frame_shapes(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerMoved(help_pos)]),
    );
    run_frame_shapes(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerButton {
            pos: help_pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }]),
    );
    run_frame_shapes(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerButton {
            pos: help_pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]),
    );
    let help_click = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    let (_, help_texts) = extract_highlights_and_texts(&help_click);
    for expected in [
        "About Crust",
        "Check for Updates...",
        "Wiki / Documentation",
    ] {
        assert!(
            help_texts.iter().any(|(text, _)| text == expected),
            "missing `{expected}` in Help menu dropdown"
        );
    }

    // Open About dialog, allow egui Window one sizing frame, then verify rendered labels.
    app.state.open_about_modal();
    let _ = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    let about_shapes = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    let (_, about_texts) = extract_highlights_and_texts(&about_shapes);
    assert!(
        about_texts
            .iter()
            .any(|(text, _)| text.contains(crate::updates::running_version()))
    );
    assert!(about_texts.iter().any(|(text, _)| text == "MIT"));
    assert!(about_texts.iter().any(|(text, _)| text == "Wiki"));
}

#[test]
fn headless_check_updates_modal_renders_and_closes_cleanly() {
    use crate::updates::UpdateCheckState;

    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.open_check_updates_modal();

    #[cfg(not(target_arch = "wasm32"))]
    {
        let (_tx, rx) = std::sync::mpsc::channel();
        app.update_rx = Some(rx);
        let _ = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
        app.update_rx = None;
    }

    for state in [
        UpdateCheckState::Idle,
        UpdateCheckState::UpToDate {
            current: "0.1.0".to_owned(),
            latest: "0.1.0".to_owned(),
            release_url: crate::updates::RELEASES_URL.to_owned(),
        },
        UpdateCheckState::UpdateAvailable {
            current: "0.1.0".to_owned(),
            latest: "0.2.0".to_owned(),
            tag_name: "v0.2.0".to_owned(),
            release_name: "Crust 0.2.0".to_owned(),
            release_url: crate::updates::RELEASES_URL.to_owned(),
            notes_excerpt: Some("- Added Help menu".to_owned()),
        },
        UpdateCheckState::Error("Offline".to_owned()),
        UpdateCheckState::WebManaged,
    ] {
        app.state.update_check = state;
        let _ = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    }

    // Close modal via Close button text location.
    let close_shapes = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    let (_, close_texts) = extract_highlights_and_texts(&close_shapes);
    let close_pos = close_texts
        .iter()
        .find(|(text, _)| text == "Close")
        .expect("missing Close button on CheckUpdates modal")
        .1
        .center();
    run_frame_shapes(
        &ctx,
        &mut app,
        viewport_input(vec![
            egui::Event::PointerMoved(close_pos),
            egui::Event::PointerButton {
                pos: close_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: close_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]),
    );
    assert_eq!(app.state.modal, ActiveModal::None);
}

#[test]
fn headless_retry_activation_with_enter_keeps_check_updates_open() {
    use crate::updates::UpdateCheckState;

    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.open_check_updates_modal();
    app.state.update_check = UpdateCheckState::Error("Offline".to_owned());

    let _ = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    let shapes = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    let (_, texts) = extract_highlights_and_texts(&shapes);
    let retry_pos = texts
        .iter()
        .find(|(text, _)| text == "Retry")
        .expect("missing Retry button on Error state")
        .1
        .center();

    run_frame_shapes(
        &ctx,
        &mut app,
        viewport_input(vec![
            egui::Event::PointerMoved(retry_pos),
            egui::Event::PointerButton {
                pos: retry_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: retry_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]),
    );
    assert_eq!(app.state.modal, ActiveModal::CheckUpdates);
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.update_rx = None;
    }
}

#[test]
fn headless_window_title_syncs_version_dirty_state_and_filename() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    let version = crust_core::version::release_version();
    assert_eq!(app.last_title, format!("Untitled - Crust v{version}"));
    assert_eq!(crate::default_window_title(), app.last_title);

    app.state
        .begin_stroke(Point::new(2, 2), PointerButton::Primary);
    app.state.end_stroke();
    let _ = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    assert_eq!(app.last_title, format!("Untitled* - Crust v{version}"));

    app.state.active_path = Some(std::path::PathBuf::from("hero.png"));
    let _ = run_frame_shapes(&ctx, &mut app, viewport_input(Vec::new()));
    assert_eq!(app.last_title, format!("hero.png* - Crust v{version}"));
}

#[test]
fn opening_a_modal_closes_popups_left_open_behind_it() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    let file_pos = file_menu_header_pos(&ctx, &mut app);
    run_frame(
        &ctx,
        &mut app,
        viewport_input(vec![egui::Event::PointerMoved(file_pos)]),
    );
    for pressed in [true, false] {
        run_frame(
            &ctx,
            &mut app,
            viewport_input(vec![egui::Event::PointerButton {
                pos: file_pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]),
        );
    }
    run_frame(&ctx, &mut app, viewport_input(Vec::new()));
    assert!(egui::Popup::is_any_open(&ctx));

    // A modal opened from elsewhere (API bridge, shortcut) must not leave it interactive.
    // One frame only: the popup is closed before it can render behind the modal,
    // not by the modal's own first-frame cleanup.
    app.state.open_settings_modal();
    run_frame(&ctx, &mut app, viewport_input(Vec::new()));
    assert!(matches!(app.state.modal, ActiveModal::Settings(_)));
    assert!(!egui::Popup::is_any_open(&ctx));
}

#[test]
fn batched_ctrl_presses_run_the_earliest_chord() {
    let batched = |first, second| {
        let mut input = key_press(first, true, false);
        input.events.extend(key_press(second, true, false).events);
        input
    };
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    run_frame(&ctx, &mut app, egui::RawInput::default());
    app.state.clear_canvas();
    assert!(app.state.history.can_undo());

    // Undo typed before Save: only Undo runs, whatever the table order.
    run_frame(&ctx, &mut app, batched(egui::Key::Z, egui::Key::S));
    assert!(!app.state.history.can_undo());
    assert_eq!(app.state.modal, ActiveModal::None);

    // A tool key typed before Ctrl+S keeps its own modifiers: Ellipse, not Open.
    let mut input = key_press(egui::Key::O, false, false);
    input
        .events
        .extend(key_press(egui::Key::Minus, true, false).events);
    run_frame(&ctx, &mut app, input);
    assert_eq!(app.state.tool, Tool::Ellipse);
    assert_eq!(app.state.modal, ActiveModal::None);
    assert!((app.state.zoom - 1.0).abs() < f32::EPSILON);

    // Save typed before Redo: only Save runs (Save As for an untitled canvas).
    run_frame(&ctx, &mut app, batched(egui::Key::S, egui::Key::Y));
    assert!(matches!(app.state.modal, ActiveModal::SaveAsPath { .. }));
    assert!(app.state.history.can_redo());
}

fn raw_key(key: egui::Key, modifiers: egui::Modifiers, repeat: bool) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat,
        modifiers,
    }
}

fn events_frame(ctx: &egui::Context, app: &mut PaintApp, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    run_frame(ctx, app, input);
}

#[test]
fn held_enter_auto_repeat_does_not_commit_a_floating_selection() {
    let none = egui::Modifiers::NONE;
    let enter = |pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: none,
    };
    let floating = |app: &PaintApp| {
        app.state
            .selection
            .as_ref()
            .is_some_and(|selection| selection.floating.is_some())
    };
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    run_frame(&ctx, &mut app, key_press(egui::Key::S, false, false));
    app.state
        .begin_stroke(Point::new(2, 2), PointerButton::Primary);
    app.state.continue_stroke(Point::new(3, 3));
    app.state.end_stroke();
    run_frame(&ctx, &mut app, key_press(egui::Key::C, true, false));

    // Enter goes down before the paste; egui reports later presses as repeats
    // until the key is released.
    events_frame(&ctx, &mut app, vec![enter(true)]);
    run_frame(&ctx, &mut app, key_press(egui::Key::V, true, false));
    assert!(floating(&app));
    events_frame(
        &ctx,
        &mut app,
        vec![egui::Event::ModifiersChanged(none), enter(true)],
    );
    assert!(floating(&app));

    events_frame(&ctx, &mut app, vec![enter(false)]);
    events_frame(&ctx, &mut app, vec![enter(true)]);
    assert!(!floating(&app));
}

#[test]
fn omni_bar_resolves_batched_input_and_leaves_modified_arrows_to_the_field() {
    let selected = |app: &PaintApp| match &app.state.modal {
        ActiveModal::OmniBar(draft) => Some((draft.query.clone(), draft.selected)),
        _ => None,
    };
    let none = egui::Modifiers::NONE;
    let down = || raw_key(egui::Key::ArrowDown, none, false);
    let up = || raw_key(egui::Key::ArrowUp, none, false);
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    run_frame(&ctx, &mut app, egui::RawInput::default());

    // Ctrl+K whose modifier is already released by the end of the frame still opens.
    events_frame(
        &ctx,
        &mut app,
        vec![
            raw_key(egui::Key::K, egui::Modifiers::COMMAND, false),
            egui::Event::ModifiersChanged(none),
        ],
    );
    assert_eq!(selected(&app), Some((String::new(), 0)));
    events_frame(&ctx, &mut app, vec![]);

    // Typing and an arrow in one frame: the arrow moves within the new results.
    events_frame(
        &ctx,
        &mut app,
        vec![egui::Event::Text("zoom".to_owned()), down()],
    );
    assert_eq!(selected(&app), Some(("zoom".to_owned(), 1)));
    // Several arrows in one frame apply their net movement.
    events_frame(&ctx, &mut app, vec![down(), down(), up()]);
    assert_eq!(selected(&app), Some(("zoom".to_owned(), 2)));
    events_frame(&ctx, &mut app, vec![up()]);
    assert_eq!(selected(&app), Some(("zoom".to_owned(), 1)));

    // Shift or Alt with an arrow is text editing, not navigation.
    for modifiers in [egui::Modifiers::SHIFT, egui::Modifiers::ALT] {
        events_frame(
            &ctx,
            &mut app,
            vec![raw_key(egui::Key::ArrowDown, modifiers, false)],
        );
        assert_eq!(selected(&app), Some(("zoom".to_owned(), 1)));
    }

    // Enter runs the highlighted row: the second "zoom" match is Zoom Out.
    events_frame(&ctx, &mut app, vec![raw_key(egui::Key::Enter, none, false)]);
    assert_eq!(selected(&app), None);
    assert!((app.state.zoom - 0.5).abs() < f32::EPSILON);
}

#[test]
fn validate_texture_dimensions_checks_renderer_and_core_limits() {
    use super::validate_texture_dimensions;

    assert!(validate_texture_dimensions(0, 10, 2048).is_err());
    assert!(validate_texture_dimensions(10, 0, 2048).is_err());
    assert!(validate_texture_dimensions(10, 10, 0).is_err());
    assert!(validate_texture_dimensions(2049, 10, 2048).is_err());
    assert!(validate_texture_dimensions(10, 2049, 2048).is_err());
    assert!(validate_texture_dimensions(crust_core::MAX_PNG_DIMENSION + 1, 1, usize::MAX).is_err());
    assert_eq!(
        validate_texture_dimensions(2048, 2048, 2048),
        Ok((2048, 2048))
    );
}

#[test]
fn sync_texture_skips_oversized_canvas_and_recovers() {
    use crust_core::Canvas;

    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    let screen = Some(egui::Rect::from_min_size(
        egui::pos2(0.0, 0.0),
        egui::vec2(800.0, 600.0),
    ));
    let render_with_limit = |app: &mut PaintApp, width: u32, height: u32| {
        app.state.canvas = Canvas::new(width, height, Color::WHITE).unwrap();
        app.state.texture_dirty = true;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: screen,
                max_texture_side: Some(1024),
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        output.textures_delta.clear();
        output.shapes
    };
    let find_texture_error_shape = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text)
                if text.galley.text().contains(needle) && clipped.clip_rect.height() > 60.0 =>
            {
                Some((clipped.clip_rect, text.galley.size()))
            }
            _ => None,
        })
    };

    // Initial oversized canvas skips upload safely without panicking.
    let shapes = render_with_limit(&mut app, 2048, 16);
    assert!(app.texture.is_none());
    let err = app.texture_error.clone().expect("texture_error recorded");
    assert!(err.contains("exceeds renderer texture limit (1024 px)"));
    assert_eq!(app.state.status_message, err);
    assert!(find_texture_error_shape(&shapes, &err).is_some());

    // Resizing back within limits uploads cleanly and clears both notices.
    let shapes = render_with_limit(&mut app, 32, 16);
    assert!(app.texture.is_some());
    assert!(app.texture_error.is_none());
    assert_eq!(app.state.status_message, "Ready");
    assert!(find_texture_error_shape(&shapes, "exceeds renderer texture limit").is_none());

    // Overflowing with a narrow 16x2048 canvas clears the stale handle and keeps
    // the error readable within the viewport (not clipped to the 16pt canvas rect).
    let shapes = render_with_limit(&mut app, 16, 2048);
    assert!(app.texture.is_none());
    let narrow_err = app.texture_error.clone().expect("texture_error recorded");
    let (clip, galley_size) =
        find_texture_error_shape(&shapes, &narrow_err).expect("narrow canvas error rendered");
    assert!(
        clip.width() > 100.0,
        "expected viewport clip rect, got width {}",
        clip.width()
    );
    assert!(
        clip.width() >= galley_size.x,
        "expected notice galley ({}) to fit within clip width ({})",
        galley_size.x,
        clip.width()
    );

    // Toggling the history timeline off and back on keeps the notice visible
    // and centered within the updated viewport rect.
    assert!(app.state.show_history_timeline);
    app.state.toggle_history_timeline();
    assert!(!app.state.show_history_timeline);
    let mut timeline_output = ctx.run_ui(
        egui::RawInput {
            screen_rect: screen,
            max_texture_side: Some(1024),
            ..Default::default()
        },
        |ui| app.render_ui(ui),
    );
    timeline_output.textures_delta.clear();
    let (hidden_clip, _) = find_texture_error_shape(&timeline_output.shapes, &narrow_err)
        .expect("error notice stays visible with history timeline hidden");
    assert!(hidden_clip.width() > 100.0);
    assert!(hidden_clip.height() > clip.height());

    app.state.toggle_history_timeline();
    assert!(app.state.show_history_timeline);
    let mut restored_output = ctx.run_ui(
        egui::RawInput {
            screen_rect: screen,
            max_texture_side: Some(1024),
            ..Default::default()
        },
        |ui| app.render_ui(ui),
    );
    restored_output.textures_delta.clear();
    assert!(find_texture_error_shape(&restored_output.shapes, &narrow_err).is_some());
}

#[test]
fn clicking_texture_error_notice_leaves_hidden_canvas_untouched() {
    use crust_core::Canvas;

    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.set_tool(Tool::Pencil);
    app.state.primary_color = Color::BLACK;
    app.state.canvas = Canvas::new(2048, 16, Color::WHITE).unwrap();
    app.state.texture_dirty = true;
    let screen = Some(egui::Rect::from_min_size(
        egui::pos2(0.0, 0.0),
        egui::vec2(800.0, 600.0),
    ));
    let frame = |app: &mut PaintApp, events: Vec<egui::Event>| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: screen,
                max_texture_side: Some(1024),
                events,
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        output.textures_delta.clear();
    };

    frame(&mut app, Vec::new());
    assert!(app.texture_error.is_some());
    let rect = app.canvas_rect.expect("canvas_rect recorded");
    let target = rect.min + egui::vec2(4.0, 4.0);
    let drag_end = target + egui::vec2(8.0, 4.0);

    frame(
        &mut app,
        vec![
            egui::Event::PointerMoved(target),
            egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerMoved(drag_end),
            egui::Event::PointerButton {
                pos: drag_end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );

    assert!(!app.state.canvas.is_dirty());
    assert!(!app.state.history.can_undo());
    assert_eq!(app.state.canvas.get_pixel(4, 4), Some(Color::WHITE));
    assert_eq!(app.state.canvas.get_pixel(12, 8), Some(Color::WHITE));
}

#[path = "tests/chrome.rs"]
mod chrome;
mod chrome_round4;
#[path = "tests/place.rs"]
mod place;
mod tool_options;
