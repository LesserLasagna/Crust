//! User-facing GUI checks through the rendered accessibility tree.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crust_app::PaintApp;
use eframe::egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::{Harness, kittest::Queryable};

fn unique_temp_png(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!(
        "crust_gui_{name}_{}_{nanos}.png",
        std::process::id()
    ))
}

fn mark_dirty_via_menu(harness: &mut Harness<'_, PaintApp>) {
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Clear Canvas").click();
    harness.run();
    harness.get_by_label("◆ modified");
}

#[test]
fn tool_selection_updates_the_status_bar() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.get_by_label("Eraser").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Eraser (1 px) · 100% · Untitled · ");
    harness.key_press(Key::B);
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Pencil (1 px) · 100% · Untitled · ");
}

#[test]
fn save_dialog_validates_empty_paths_and_can_be_cancelled() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::S);
    harness.run();
    harness.get_by_label("Save PNG As");
    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit("");
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label("Enter a file path");
    harness.get_by_label("Save PNG As");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Save PNG As").is_none());
}

#[test]
fn opening_a_dialog_focuses_its_first_text_field() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::O);
    harness.run();
    harness.get_by_label("Open PNG");
    harness.event(Event::Text("missing.png".to_owned()));
    harness.run();
    assert_eq!(
        harness.get_by_label("PNG file path:").value().as_deref(),
        Some("missing.png")
    );

    harness.key_press(Key::Escape);
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("New Canvas");
    harness.event(Event::Text("4".to_owned()));
    harness.run();
    assert_eq!(
        harness.get_by_label("Width:").value().as_deref(),
        Some("8004")
    );
}

#[test]
fn unsaved_changes_modal_cancel_and_discard_flow() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    mark_dirty_via_menu(&mut harness);

    // Ctrl+N opens ConfirmUnsaved; Cancel preserves dirty state and suppresses New Canvas
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Save");
    harness.get_by_label("Discard");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Unsaved Changes").is_none());
    assert!(harness.query_by_label("New Canvas").is_none());
    harness.get_by_label("◆ modified");

    // Ctrl+O opens ConfirmUnsaved; Discard proceeds to Open PNG
    harness.key_press_modifiers(Modifiers::COMMAND, Key::O);
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Discard").click();
    harness.run();
    assert!(harness.query_by_label("Unsaved Changes").is_none());
    harness.get_by_label("Open PNG");
    harness.key_press(Key::Escape);
    harness.run();

    // File -> Quit opens ConfirmUnsaved; Discard closes modal and triggers quit
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Quit").click();
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Discard").click();
    harness.run_steps(2);
    assert!(harness.query_by_label("Unsaved Changes").is_none());
}

#[test]
fn unsaved_changes_save_routes_through_save_as_with_focus_and_continues() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    mark_dirty_via_menu(&mut harness);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Save").click();
    harness.run();
    harness.get_by_label("Save PNG As");

    // Verify transitioning from ConfirmUnsaved -> SaveAsPath automatically focuses the path field
    harness.event(Event::Text("_focused".to_owned()));
    harness.run();
    assert_eq!(
        harness.get_by_label("PNG file path:").value().as_deref(),
        Some("untitled.png_focused")
    );

    let path = unique_temp_png("unsaved_save_continue");
    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit(&path.display().to_string());
    harness.run();

    harness.get_by_label("OK").click();
    harness.run();
    assert!(path.exists());
    harness.get_by_label("New Canvas");
    assert!(std::fs::remove_file(&path).is_ok());
}

#[test]
fn image_menu_rotates_canvas_and_inverts_colors() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    harness.get_by_label("Image").click();
    harness.run();
    harness.get_by_label("Rotate 90° CW").click();
    harness.run();
    harness.get_by_label("(-, -) · 600x800 · Pencil (1 px) · 100% · Untitled · ");
    harness.get_by_label("◆ modified");
    harness.get_by_label("Rotated 90° CW (600x800)");

    harness.get_by_label("Image").click();
    harness.run();
    harness.get_by_label("Invert Colors").click();
    harness.run();
    harness.get_by_label("(-, -) · 600x800 · Pencil (1 px) · 100% · Untitled · ");
    harness.get_by_label("Inverted colors");

    for (item, dims, status) in [
        ("Rotate 90° CCW", "800x600", "Rotated 90° CCW (800x600)"),
        ("Rotate 180°", "800x600", "Rotated 180°"),
        ("Flip Horizontal", "800x600", "Flipped horizontally"),
        ("Flip Vertical", "800x600", "Flipped vertically"),
    ] {
        harness.get_by_label("Image").click();
        harness.run();
        harness.get_by_label(item).click();
        harness.run();
        harness.get_by_label(&format!(
            "(-, -) · {dims} · Pencil (1 px) · 100% · Untitled · "
        ));
        harness.get_by_label(status);
    }
}

fn click_canvas(harness: &mut Harness<'_, PaintApp>) {
    let pos = eframe::egui::pos2(320.0, 160.0);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.event(Event::PointerMoved(pos));
    harness.event(button(true));
    harness.run();
    harness.event(button(false));
    harness.run();
}

#[test]
fn text_tool_places_typed_text_with_the_place_button() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.key_press(Key::T);
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Text (16 px) · 100% · Untitled · ");
    click_canvas(&mut harness);
    harness.get_by_label("Place Text");
    harness
        .query_all_by_label("Font size:")
        .next()
        .unwrap()
        .set_value_accesskit(24.0);
    harness.run();
    harness.get_by_label_contains(" · Text (24 px) · ");
    harness.event(Event::Text("Hello".to_owned()));
    harness.run();
    assert_eq!(
        harness.get_by_label("Text:").value().as_deref(),
        Some("Hello")
    );
    harness.get_by_label("✔ clean");

    harness.get_by_label("Place").click();
    harness.run();
    assert!(harness.query_by_label("Place Text").is_none());
    harness.get_by_label("◆ modified");
    harness.get_by_label("Placed text");
}

#[test]
fn text_tool_cancel_and_escape_leave_the_canvas_clean() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.get_by_label("Text").click();
    harness.run();
    click_canvas(&mut harness);
    harness.event(Event::Text("Draft".to_owned()));
    harness.run();
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Place Text").is_none());
    harness.get_by_label("Canceled text");

    click_canvas(&mut harness);
    harness.event(Event::Text("Draft".to_owned()));
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.query_by_label("Place Text").is_none());
    harness.get_by_label("✔ clean");
}

#[test]
fn pixel_chrome_quick_controls_and_palette_swap() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    harness.get_by_label("CRUST");
    let doc_chip_rect = harness.get_by_label("Untitled · 800×600").rect();
    assert!(
        doc_chip_rect.max.x <= 800.0 && doc_chip_rect.min.x >= 0.0,
        "document chip clipped outside viewport: {doc_chip_rect:?}"
    );
    harness.get_by_label("Fill").click();
    harness.run();
    harness.get_by_label("8").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Fill (8 px) · 100% · Untitled · ");

    harness.get_by_label("+").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Fill (8 px) · 200% · Untitled · ");
    harness.get_by_label("-").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Fill (8 px) · 100% · Untitled · ");
    harness.get_by_label("+").click();
    harness.run();
    harness.get_by_label("200%").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Fill (8 px) · 100% · Untitled · ");

    harness.get_by_label("Swap").click();
    harness.run();
    harness.get_by_label("#FFFFFF");
    harness.get_by_label("Swap").click();
    harness.run();
    harness.get_by_label("#000000");

    click_canvas(&mut harness);
    harness.get_by_label("◆ modified");
    harness.get_by_label("Quick Undo").click();
    harness.run();
    harness.get_by_label("✔ clean");
    harness.get_by_label("Quick Redo").click();
    harness.run();
    harness.get_by_label("◆ modified");

    // Quick controls must not mutate canvas behind an open confirmation modal.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Quick Undo").click();
    harness.run();
    harness.get_by_label("Cancel").click();
    harness.run();
    harness.get_by_label("◆ modified");
}
