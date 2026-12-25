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
