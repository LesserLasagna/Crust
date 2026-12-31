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
    for label in [
        "Readable sans font (minimum 12px)",
        "Large pointer & touch targets (minimum 28×28px)",
        "Static 2px focus rings & reduced flash overlays",
    ] {
        let node = harness.get_by_label(label).accesskit_node();
        assert_eq!(node.toggled(), Some(Toggled::True));
        assert!(
            node.is_disabled(),
            "granular override '{label}' should be disabled while master mode is active"
        );
    }
    harness.get_by_label("Enabled by Accessible UI mode above.");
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
fn checkbox_space_activation_preserves_keyboard_focus_across_live_preview() {
    use eframe::egui::Key;

    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Accessibility").click();
    harness.run();
    harness.run_steps(2);

    // Master checkbox: focus, activate with Space, advance preview frame, confirm focus stays.
    let master_label = "Accessible UI mode (WCAG AAA high contrast)";
    harness.get_by_label(master_label).focus();
    harness.run();
    assert!(harness.get_by_label(master_label).is_focused());
    harness.key_press(Key::Space);
    harness.run();
    harness.run_steps(2);
    assert_eq!(
        harness
            .get_by_label(master_label)
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    assert!(
        harness.get_by_label(master_label).is_focused(),
        "master accessibility checkbox lost keyboard focus after Space live-preview toggle"
    );

    // Turn master back off with Space so the standalone checkbox is interactive again.
    harness.key_press(Key::Space);
    harness.run();
    harness.run_steps(2);
    assert_eq!(
        harness
            .get_by_label(master_label)
            .accesskit_node()
            .toggled(),
        Some(Toggled::False)
    );
    assert!(harness.get_by_label(master_label).is_focused());

    // Standalone strong-focus checkbox: focus, activate with Space, advance preview frame.
    let focus_label = "Static 2px focus rings & reduced flash overlays";
    harness.get_by_label(focus_label).focus();
    harness.run();
    assert!(harness.get_by_label(focus_label).is_focused());
    harness.key_press(Key::Space);
    harness.run();
    harness.run_steps(2);
    assert_eq!(
        harness.get_by_label(focus_label).accesskit_node().toggled(),
        Some(Toggled::True)
    );
    assert!(
        harness.get_by_label(focus_label).is_focused(),
        "standalone strong-focus checkbox lost keyboard focus after Space live-preview toggle"
    );
}

#[test]
fn palette_accesskit_names_status_redundancy_and_save_persistence() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    // Canonical Color-keyed palette swatch names and FG/BG stack label exist.
    harness.get_by_role_and_label(Role::Button, "Black (#000000)");
    harness.get_by_role_and_label(Role::Button, "Dark Gray (#808080)");
    harness.get_by_role_and_label(Role::Button, "Teal (#008080)");
    harness.get_by_role_and_label(Role::Button, "Red (#FF0000)");
    harness.get_by_role_and_label(Role::Button, "Magenta (#FF00FF)");
    harness.get_by_role_and_label(Role::Button, "White (#FFFFFF)");
    harness.get_by_label("FG/BG colors (FG #000000, BG #FFFFFF) — click to swap");
    // Status badge pairs Icon + Shape + Word ("clean").
    harness.get_by_role_and_label(Role::Label, "clean");

    // Keyboard activation (Enter and Space) selects palette swatches as foreground color.
    harness.get_by_label("Red (#FF0000)").focus();
    harness.run();
    harness.key_press(eframe::egui::Key::Enter);
    harness.run();
    harness.get_by_role_and_label(Role::Label, "#FF0000");

    harness.get_by_label("Blue (#0000FF)").focus();
    harness.run();
    harness.key_press(eframe::egui::Key::Space);
    harness.run();
    harness.get_by_role_and_label(Role::Label, "#0000FF");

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
