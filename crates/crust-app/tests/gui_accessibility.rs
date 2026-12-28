//! End-to-end `egui_kittest` checks for WCAG AAA Accessibility Mode (`#211`).

#![cfg(not(target_arch = "wasm32"))]

use crust_app::PaintApp;
use eframe::egui::accesskit::{Role, Toggled};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

#[test]
fn settings_accessibility_mode_previews_live_switches_polarity_and_cancels() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Accessibility").click();
    harness.run();
    harness.run_steps(2);

    // Master toggle enables all granular flags and scales targets to >= 28px.
    harness
        .get_by_label("Accessible UI mode (WCAG AAA high contrast)")
        .click();
    harness.run();
    harness.run_steps(2);

    assert_eq!(
        harness
            .get_by_label("A11y Dark (AAA)")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        harness
            .get_by_label("Readable sans font (minimum 12px)")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        harness
            .get_by_label("Large pointer & touch targets (minimum 28×28px)")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        harness
            .get_by_label("Static 2px focus rings & reduced flash overlays")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    let black_rect = harness.get_by_label("Black (#000000)").rect();
    assert!(
        black_rect.width() >= 27.5 && black_rect.height() >= 27.5,
        "expected >= 28x28 palette swatch under AAA mode, got {black_rect:?}"
    );

    // Switch polarity to A11y Light (AAA), then Cancel to roll back.
    harness.get_by_label("A11y Light (AAA)").click();
    harness.run();
    assert_eq!(
        harness
            .get_by_label("A11y Light (AAA)")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    harness.get_by_label("Cancel").click();
    harness.run();
    harness.run_steps(2);

    let reverted_rect = harness.get_by_label("Black (#000000)").rect();
    assert!(
        reverted_rect.width() < 24.0,
        "expected default 18x18 swatch restored after Cancel, got {reverted_rect:?}"
    );
}

#[test]
fn palette_accesskit_names_status_redundancy_and_save_persistence() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    // Canonical named palette swatches and FG/BG stack label exist.
    harness.get_by_role_and_label(Role::Button, "Black (#000000)");
    harness.get_by_role_and_label(Role::Button, "Red (#FF0000)");
    harness.get_by_role_and_label(Role::Button, "White (#FFFFFF)");
    harness.get_by_label("FG/BG colors (FG #000000, BG #FFFFFF) — click to swap");
    // Status badge pairs Icon + Shape + Word ("clean").
    harness.get_by_role_and_label(Role::Label, "clean");

    // Save enables AAA mode cleanly and survives closing Settings.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Accessibility").click();
    harness.run();
    harness.run_steps(2);
    harness
        .get_by_label("Accessible UI mode (WCAG AAA high contrast)")
        .click();
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();
    harness.run_steps(2);

    let persisted_rect = harness.get_by_label("Black (#000000)").rect();
    assert!(
        persisted_rect.width() >= 27.5 && persisted_rect.height() >= 27.5,
        "expected >= 28x28 palette swatch after Save, got {persisted_rect:?}"
    );
}
