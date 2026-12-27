use super::*;

#[test]
fn headless_place_image_modal_preview_cancel_commit_and_undo() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(10, 10, Color::WHITE).unwrap();
    assert!(app.state.canvas.set_pixel(0, 0, Color::RED));
    app.state.secondary_color = Color::GREEN;

    let mut overlay = crust_core::Canvas::new(20, 15, Color::TRANSPARENT).unwrap();
    assert!(overlay.set_pixel(1, 0, Color::BLUE));
    let overlay_path =
        std::env::temp_dir().join(format!("crust_app_place_modal_{}.png", std::process::id()));
    overlay.save_png(&overlay_path).unwrap();

    // Error keeps modal open without mutating canvas or history.
    app.state.modal = ActiveModal::PlaceImagePath {
        path_text: "/nonexistent_crust_place_test.png".to_owned(),
        error: None,
    };
    run_frame(&ctx, &mut app, egui::RawInput::default());
    run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
    assert!(matches!(
        app.state.modal,
        ActiveModal::PlaceImagePath { error: Some(_), .. }
    ));
    assert_eq!(app.state.canvas.width(), 10);
    assert!(!app.state.history.can_undo());

    // Valid path closes modal, expands with secondary_color, and composites preview.
    app.state.modal = ActiveModal::PlaceImagePath {
        path_text: overlay_path.display().to_string(),
        error: None,
    };
    run_frame(&ctx, &mut app, egui::RawInput::default());
    run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
    assert_eq!(app.state.modal, ActiveModal::None);
    assert_eq!(app.state.canvas.width(), 20);
    assert_eq!(app.state.canvas.height(), 15);
    assert_eq!(app.state.canvas.get_pixel(15, 12), Some(Color::GREEN));
    let preview = app.state.display_rgba();
    assert_eq!(&preview[0..4], &[255, 0, 0, 255]);
    assert_eq!(&preview[4..8], &[0, 0, 255, 255]);

    // Escape cancels and restores 10x10 canvas without pushing history.
    run_frame(&ctx, &mut app, key_press(egui::Key::Escape, false, false));
    assert_eq!(app.state.canvas.width(), 10);
    assert_eq!(app.state.canvas.height(), 10);
    assert_eq!(app.state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert!(!app.state.history.can_undo());

    // Place again, commit with Enter, then single Undo restores 10x10.
    app.state.modal = ActiveModal::PlaceImagePath {
        path_text: overlay_path.display().to_string(),
        error: None,
    };
    run_frame(&ctx, &mut app, egui::RawInput::default());
    run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
    run_frame(&ctx, &mut app, key_press(egui::Key::Enter, false, false));
    assert!(app.state.selection.is_none());
    assert_eq!(app.state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert_eq!(app.state.canvas.get_pixel(1, 0), Some(Color::BLUE));
    assert!(app.state.undo());
    assert_eq!(app.state.canvas.width(), 10);
    assert_eq!(app.state.canvas.height(), 10);
    assert_eq!(app.state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert!(!app.state.history.can_undo());

    let _ = std::fs::remove_file(&overlay_path);
}

#[test]
fn crop_to_selection_on_placed_image_composites_alpha_with_single_undo() {
    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(6, 6, Color::WHITE).unwrap();
    assert!(app.state.canvas.set_pixel(0, 0, Color::RED));
    assert!(app.state.canvas.set_pixel(1, 0, Color::BLACK));

    let mut overlay = crust_core::Canvas::new(4, 4, Color::TRANSPARENT).unwrap();
    assert!(overlay.set_pixel(1, 0, Color::rgba(0, 0, 255, 128)));
    assert!(overlay.set_pixel(2, 0, Color::GREEN));

    app.state.place_imported_canvas(&overlay, None).unwrap();
    app.state.crop_to_selection();

    assert!(app.state.selection.is_none());
    assert_eq!(app.state.canvas.width(), 4);
    assert_eq!(app.state.canvas.height(), 4);
    // Transparent overlay pixel preserves underlying RED.
    assert_eq!(app.state.canvas.get_pixel(0, 0), Some(Color::RED));
    // Semi-transparent BLUE over BLACK blends rather than raw-blitting.
    let blended = app.state.canvas.get_pixel(1, 0).unwrap();
    assert_eq!(blended.a, 255);
    assert!(blended.b > 100 && blended.b < 200);
    // Opaque GREEN overwrites.
    assert_eq!(app.state.canvas.get_pixel(2, 0), Some(Color::GREEN));

    // Single Undo restores original 6x6 canvas.
    assert!(app.state.undo());
    assert_eq!(app.state.canvas.width(), 6);
    assert_eq!(app.state.canvas.height(), 6);
    assert_eq!(app.state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert!(!app.state.history.can_undo());
}

#[test]
fn transforming_placed_image_preserves_place_image_history_label() {
    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(6, 6, Color::WHITE).unwrap();
    let mut overlay = crust_core::Canvas::new(4, 4, Color::TRANSPARENT).unwrap();
    assert!(overlay.set_pixel(0, 0, Color::BLUE));

    app.state.place_imported_canvas(&overlay, None).unwrap();
    app.state
        .apply_transform(crust_core::ImageTransform::FlipHorizontal);
    app.state.commit_floating_selection();

    assert_eq!(app.state.canvas.get_pixel(3, 0), Some(Color::BLUE));
    assert_eq!(app.state.history.undo_len(), 1);
    assert_eq!(
        app.state.history_state_title(app.state.history.cursor()),
        "Place Image"
    );
}

#[test]
fn place_image_modal_preserves_text_draft_on_open_cancel_and_error() {
    use crust_core::Point;

    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(16, 16, Color::WHITE).unwrap();
    app.state.set_tool(crust_core::Tool::Text);
    app.state
        .begin_stroke(Point::new(2, 2), crate::state::PointerButton::Primary);
    if let Some(entry) = &mut app.state.text_entry {
        entry.text.push_str("hello");
    }
    assert!(app.state.text_entry.is_some());

    // Opening Place Image modal keeps text draft alive.
    app.state.open_place_modal();
    assert!(app.state.text_entry.is_some());

    // Canceling modal keeps text draft alive.
    app.state.close_modal();
    assert!(app.state.text_entry.is_some());

    // Validation error keeps text draft alive.
    app.state.open_place_modal();
    if let ActiveModal::PlaceImagePath { path_text, .. } = &mut app.state.modal {
        "/nonexistent_place_text_draft.png".clone_into(path_text);
    }
    app.state.confirm_place_image_path();
    assert!(app.state.text_entry.is_some());
}

#[test]
fn full_canvas_placed_image_commits_on_surrounding_viewport_click_with_single_undo() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(10, 10, Color::WHITE).unwrap();
    assert!(app.state.canvas.set_pixel(0, 0, Color::RED));

    let mut overlay = crust_core::Canvas::new(20, 15, Color::TRANSPARENT).unwrap();
    assert!(overlay.set_pixel(1, 0, Color::BLUE));
    app.state.place_imported_canvas(&overlay, None).unwrap();

    run_frame(&ctx, &mut app, egui::RawInput::default());
    let rect = app.canvas_rect.expect("canvas_rect recorded");
    // Click well outside canvas_rect and outside resize handles, in the surrounding viewport.
    let outside = rect.max + egui::vec2(40.0, 40.0);
    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(outside),
                egui::Event::PointerButton {
                    pos: outside,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: outside,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
    );

    assert!(app.state.selection.is_none());
    assert_eq!(app.state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert_eq!(app.state.canvas.get_pixel(1, 0), Some(Color::BLUE));
    assert_eq!(
        app.state.history_state_title(app.state.history.cursor()),
        "Place Image"
    );
    assert!(app.state.undo());
    assert_eq!(app.state.canvas.width(), 10);
    assert_eq!(app.state.canvas.height(), 10);
}

#[test]
fn place_imported_canvas_rejects_oversized_dimensions_before_copying() {
    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(10, 10, Color::WHITE).unwrap();
    app.state.set_max_texture_side(Some(4096));

    // 8192x2048 fits 64 MiB RGBA budget (64 MiB) but exceeds max_texture_side (4096).
    let oversized = crust_core::Canvas::new(8192, 2048, Color::TRANSPARENT).unwrap();
    let err = app
        .state
        .place_imported_canvas(&oversized, None)
        .unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(app.state.canvas.width(), 10);
    assert_eq!(app.state.canvas.height(), 10);
    assert!(app.state.selection.is_none());
    assert!(!app.state.history.can_undo());
}

#[test]
fn headless_selection_resize_handle_drag_with_shift_lock() {
    use crate::app::selection_handles;
    use crate::state::SelectionResizeHandle;

    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(16, 16, Color::WHITE).unwrap();
    let mut patch_rgba = Vec::with_capacity(4 * 2 * 4);
    for _ in 0..8 {
        patch_rgba.extend_from_slice(&[0, 0, 255, 255]);
    }
    let patch = crust_core::SelectionBuffer::from_rgba(4, 2, patch_rgba).unwrap();
    app.state.place_pasted_patch(patch, None).unwrap();

    run_frame(&ctx, &mut app, egui::RawInput::default());
    let rect = app.canvas_rect.expect("canvas_rect recorded");
    let outline = app.state.selection_outline_rect().unwrap();
    let se_center = selection_handles::handle_center(
        rect,
        outline,
        app.state.zoom,
        SelectionResizeHandle::SouthEast,
    );
    let drag_target = rect.min + egui::vec2(8.0 * app.state.zoom, 10.0 * app.state.zoom);

    // Frame 1: move to SouthEast handle and press primary with Shift held.
    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![
                egui::Event::ModifiersChanged(egui::Modifiers::SHIFT),
                egui::Event::PointerMoved(se_center),
                egui::Event::PointerButton {
                    pos: se_center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::SHIFT,
                },
            ],
            ..Default::default()
        },
    );
    // Frame 2: drag to target -> 4x2 (2:1) dragged to width 8 locks height to 4.
    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![
                egui::Event::ModifiersChanged(egui::Modifiers::SHIFT),
                egui::Event::PointerMoved(drag_target),
            ],
            ..Default::default()
        },
    );
    assert!(app.state.selection_resize_drag.is_some());
    assert_eq!(app.state.selection_outline_rect(), Some((0, 0, 20, 10)));

    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![egui::Event::PointerButton {
                pos: drag_target,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::SHIFT,
            }],
            ..Default::default()
        },
    );
    assert!(app.state.selection_resize_drag.is_none());
    assert_eq!(app.state.selection_outline_rect(), Some((0, 0, 20, 10)));
    assert_eq!(app.state.status_message, "Resized selection to 20x10");
}

#[test]
fn viewport_drag_from_short_caption_crossing_bounds_before_drag_recognition_moves_draft() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(64, 48, Color::WHITE).unwrap();
    app.state.set_tool(crust_core::Tool::Text);
    app.state.begin_text_entry(
        crust_core::Point::new(20, 20),
        crate::state::PointerButton::Primary,
    );
    app.state.set_text_entry_text("E");

    run_frame(&ctx, &mut app, egui::RawInput::default());
    let rect = app.canvas_rect.expect("canvas_rect recorded");
    let press_pos = rect.min + egui::vec2(21.0 * app.state.zoom, 21.0 * app.state.zoom);
    let outside_pos = rect.min + egui::vec2(45.0 * app.state.zoom, 38.0 * app.state.zoom);

    // Frame 1: press inside short caption "E".
    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(press_pos),
                egui::Event::PointerButton {
                    pos: press_pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
    );
    // Frame 2: jump outside "E" bounds in one step so drag_started fires outside bounds.
    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![egui::Event::PointerMoved(outside_pos)],
            ..Default::default()
        },
    );
    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![egui::Event::PointerButton {
                pos: outside_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
    );

    let entry = app
        .state
        .text_entry
        .as_ref()
        .expect("short caption should still be open after drag");
    assert_eq!(entry.text, "E");
    assert_eq!(entry.origin, crust_core::Point::new(44, 37));
    assert!(!app.state.canvas.is_dirty());
    assert!(!app.state.history.can_undo());
}

#[test]
fn idle_text_overlay_frames_preserve_low_alpha_foreground_and_outline_colors() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(64, 48, Color::WHITE).unwrap();
    app.state.set_tool(crust_core::Tool::Text);
    app.state.begin_text_entry(
        crust_core::Point::new(4, 4),
        crate::state::PointerButton::Primary,
    );
    app.state.set_text_entry_text("A");
    let low_fg = Color::rgba(100, 50, 25, 1);
    let low_outline = Color::rgba(10, 20, 30, 1);
    app.state.set_text_entry_color(low_fg);
    app.state.set_text_entry_outline_width(2);
    app.state.set_text_entry_outline_color(low_outline);

    run_frame(&ctx, &mut app, egui::RawInput::default());
    run_frame(&ctx, &mut app, egui::RawInput::default());

    let entry = app.state.text_entry.as_ref().unwrap();
    assert_eq!(entry.color, low_fg);
    assert_eq!(entry.outline_color, low_outline);
}

#[test]
fn shift_enter_commits_floating_selection_when_no_text_draft_is_open() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(10, 10, Color::WHITE).unwrap();
    let patch = crust_core::SelectionBuffer::from_rgba(2, 2, [0, 0, 255, 255].repeat(4)).unwrap();
    app.state.place_pasted_patch(patch, None).unwrap();
    assert!(app.state.text_entry.is_none());

    run_frame(&ctx, &mut app, egui::RawInput::default());
    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::SHIFT,
            }],
            ..Default::default()
        },
    );

    assert!(app.state.selection.is_none());
    assert_eq!(app.state.canvas.get_pixel(0, 0), Some(Color::BLUE));
    assert_eq!(app.state.history.undo_len(), 1);
}

#[test]
fn delete_selection_followed_by_ctrl_z_and_ctrl_y_with_button_focus() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new();
    app.state.canvas = crust_core::Canvas::new(10, 10, Color::WHITE).unwrap();
    app.state.set_primary_color(Color::RED);
    app.state.begin_stroke(
        crust_core::Point::new(2, 2),
        crate::state::PointerButton::Primary,
    );
    app.state.end_stroke();
    assert_eq!(app.state.canvas.get_pixel(2, 2), Some(Color::RED));

    app.state.set_tool(crust_core::Tool::Select);
    app.state.begin_stroke(
        crust_core::Point::new(1, 1),
        crate::state::PointerButton::Primary,
    );
    app.state.continue_stroke(crust_core::Point::new(3, 3));
    app.state.end_stroke();
    app.state.delete_selection();
    assert_eq!(app.state.canvas.get_pixel(2, 2), Some(Color::WHITE));
    assert_eq!(app.state.history.undo_len(), 2);

    // Non-text widget focus (text_focus=true, text_edit_focused=false) must not swallow Ctrl+Z/Y.
    run_frame(&ctx, &mut app, egui::RawInput::default());
    let key_cmd = |key, shift| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers {
            command: true,
            ctrl: true,
            shift,
            ..Default::default()
        },
    };
    ctx.input(|i| {
        let mut input = i.clone();
        input.events = vec![key_cmd(egui::Key::Z, false)];
        assert_eq!(
            app.shortcut_from_input(&input, true, false),
            Some(crate::state::ShortcutCommand::Undo)
        );
    });

    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![key_cmd(egui::Key::Z, false)],
            ..Default::default()
        },
    );
    assert_eq!(app.state.canvas.get_pixel(2, 2), Some(Color::RED));

    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![key_cmd(egui::Key::Y, false)],
            ..Default::default()
        },
    );
    assert_eq!(app.state.canvas.get_pixel(2, 2), Some(Color::WHITE));

    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![key_cmd(egui::Key::Z, false)],
            ..Default::default()
        },
    );
    assert_eq!(app.state.canvas.get_pixel(2, 2), Some(Color::RED));

    run_frame(
        &ctx,
        &mut app,
        egui::RawInput {
            events: vec![key_cmd(egui::Key::Z, true)],
            ..Default::default()
        },
    );
    assert_eq!(app.state.canvas.get_pixel(2, 2), Some(Color::WHITE));
}
