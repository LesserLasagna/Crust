//! Meme text GUI integration checks through the rendered accessibility tree.

#![cfg(not(target_arch = "wasm32"))]

use crust_app::PaintApp;
use eframe::egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::{Harness, kittest::Queryable};

fn click_canvas_at(harness: &mut Harness<'_, PaintApp>, pos: eframe::egui::Pos2) {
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
fn text_tool_meme_controls_multiline_alignment_and_commit() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.run();

    harness.get_by_label("Text").click();
    harness.run();
    click_canvas_at(&mut harness, eframe::egui::pos2(320.0, 160.0));
    harness.get_by_label("Place Text");

    // Multi-line input with Shift+Enter, Center align, and Outline control.
    harness.event(Event::Text("TOP".to_owned()));
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    harness.event(Event::Text("BOTTOM".to_owned()));
    harness.run();

    harness.get_by_label("Center").click();
    harness.run();
    // Shift+Enter after clicking Center (focus outside text field) must NOT commit.
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    harness.run();
    harness.get_by_label("Place Text");

    // Distinct accessible labels for foreground and outline color wells (even when both are black).
    harness.get_by_label("Text color:");
    harness.get_by_label("Outline:");
    harness.get_by_label("Outline color:");

    // Plain Enter commits as one Text history step.
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.query_by_label("Place Text").is_none());
    harness.get_by_label("History 2: Text");
}

#[test]
fn long_multiline_draft_keeps_controls_reachable_and_uncovered_shift_enter_does_not_commit() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.run();

    harness.get_by_label("Text").click();
    harness.run();
    click_canvas_at(&mut harness, eframe::egui::pos2(320.0, 160.0));
    harness.get_by_label("Place Text");

    // Move focus off TextEdit so Ctrl+K opens Omni Bar, dismiss it, then send Shift+Enter.
    harness.get_by_label("Center").click();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    harness.run();
    harness.get_by_label("Place Text");

    // Paste a 25-line caption; controls must remain inside the window/screen and clickable.
    let long_caption = (1..=25)
        .map(|i| format!("Line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    harness.event(Event::Text(long_caption));
    harness.run();

    harness.get_by_label("Place").click();
    harness.run();
    assert!(harness.query_by_label("Place Text").is_none());
    harness.get_by_label("History 2: Text");
}
