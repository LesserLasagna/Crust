//! End-to-end `egui_kittest` checks for contextual tool options, pixel-dot presets,
//! `Outline`/`Filled` toggles, `Reset colors`, and `Slim Rail + Top Context Strip`.

#![cfg(not(target_arch = "wasm32"))]

use crust_app::PaintApp;
use eframe::egui::accesskit::{Role, Toggled};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

#[test]
fn contextual_tool_options_and_presets_drive_state_end_to_end() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    // Pencil default shows 02 // PENCIL controls and pixel-dot cards.
    harness.get_by_label("8").click();
    harness.run();
    harness.get_by_label("Increase brush size").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Pencil (9 px) · 100% · Untitled · ");
    harness.get_by_label("Decrease brush size").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Pencil (8 px) · 100% · Untitled · ");

    // Rect exposes Outline / Filled pixel-art segmented toggle and updates selection state.
    harness.get_by_label("Rect").click();
    harness.run();
    harness.get_by_label("Filled").click();
    harness.run();
    assert_eq!(
        harness.get_by_label("Filled").accesskit_node().toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        harness.get_by_label("Outline").accesskit_node().toggled(),
        Some(Toggled::False)
    );
    harness.get_by_label("Outline").click();
    harness.run();
    assert_eq!(
        harness.get_by_label("Outline").accesskit_node().toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        harness.get_by_label("Filled").accesskit_node().toggled(),
        Some(Toggled::False)
    );

    // Text exposes [8, 16, 24, 32, 48, 64] presets before placement and updates selected state.
    harness.get_by_label("Text").click();
    harness.run();
    harness.get_by_label("32 px").click();
    harness.run();
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Button, "32 px")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    harness.get_by_role_and_label(Role::Label, "32 px");
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Button, "8 px")
            .accesskit_node()
            .toggled(),
        Some(Toggled::False)
    );

    // Select exposes 6 action tiles.
    harness.get_by_label("Select").click();
    harness.run();
    for label in ["Cut", "Copy", "Paste", "Crop", "Flip H", "Flip V"] {
        harness.get_by_label(label);
    }

    // Fill exposes active color telemetry and Reset colors restores #000000.
    harness.get_by_label("Fill").click();
    harness.run();
    harness.get_by_label("Swap").click();
    harness.run();
    harness.get_by_label("#FFFFFF");
    harness.get_by_label("Reset colors").click();
    harness.run();
    harness.get_by_label("#000000");
}

#[test]
fn settings_switches_to_slim_rail_top_strip_and_cancels_cleanly() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Interface").click();
    harness.run();
    // Allow egui's centered Settings Window + ScrollArea to finish re-anchoring after tab switch.
    harness.run_steps(2);
    harness
        .get_by_label("Slim Rail + Top Context Strip")
        .click();
    harness.run();

    // Slim layout preview takes effect immediately: slim left rail holds 36x36 tiles (max.x <= 54).
    assert_eq!(
        harness
            .get_by_label("Slim Rail + Top Context Strip")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    let slim_pencil_rect = harness.get_by_label("Pencil").rect();
    assert!(
        slim_pencil_rect.max.x <= 54.0,
        "expected slim left rail after preview click, got Pencil rect {slim_pencil_rect:?}"
    );

    harness.get_by_label("Cancel").click();
    harness.run();

    // After Cancel, the 176 pt contextual sidebar returns immediately.
    let restored_pencil_rect = harness.get_by_label("Pencil").rect();
    assert!(
        restored_pencil_rect.max.x > 54.0,
        "expected contextual sidebar restored after Cancel, got Pencil rect {restored_pencil_rect:?}"
    );
    harness.get_by_label("16C");

    // Reopen and verify Contextual Sidebar radio remains selected after Cancel.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Interface").click();
    harness.run();
    assert_eq!(
        harness
            .get_by_label("Contextual Sidebar")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        harness
            .get_by_label("Slim Rail + Top Context Strip")
            .accesskit_node()
            .toggled(),
        Some(Toggled::False)
    );
    harness.get_by_label("Cancel").click();
    harness.run();
}
