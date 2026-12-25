//! GUI integration tests for Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z Undo/Redo reliability.

#![cfg(not(target_arch = "wasm32"))]

use crust_app::PaintApp;
use eframe::egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::{Harness, kittest::Queryable};

#[test]
fn ctrl_z_and_ctrl_y_undo_and_redo_after_edit_and_button_focus() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.run();

    // 1. Paint a pixel on the canvas.
    harness.key_press(Key::B);
    harness.run();
    let pos = eframe::egui::pos2(320.0, 160.0);
    harness.event(Event::PointerMoved(pos));
    harness.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    harness.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    harness.get_by_label("History 2: Pencil");

    // 2. Click a non-text toolbar button so egui_wants_keyboard_input() is true (non-text focus).
    harness.get_by_label("Pencil").click();
    harness.run();

    // 3. Ctrl+Z undoes Pencil identically to Undo button.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    harness.get_by_label("Undid last edit");

    // 4. Ctrl+Y redoes Pencil identically to Redo button.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    harness.run();
    harness.get_by_label("Redid edit");

    // 5. Ctrl+Z then Ctrl+Shift+Z also undoes and redoes.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    harness.get_by_label("Undid last edit");
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    harness.get_by_label("Redid edit");
}
