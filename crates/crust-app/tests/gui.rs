//! User-facing GUI checks through the rendered accessibility tree.

use crust_app::PaintApp;
use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::{Harness, kittest::Queryable};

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
