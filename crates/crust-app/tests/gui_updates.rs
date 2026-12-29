//! End-to-end `egui_kittest` checks for the non-blocking update available popup (`#206`).

#![cfg(not(target_arch = "wasm32"))]

use crust_app::PaintApp;
use eframe::egui::accesskit::{Role, Toggled};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

const RELEASES_URL: &str = "https://github.com/LesserLasagna/Crust/releases";

#[test]
fn update_popup_is_non_blocking_allows_canvas_edits_and_supports_dismiss_and_skip() {
    let mut app = PaintApp::new();
    assert!(app.notify_update_available("0.1.0", "v0.2.0", "Release 0.2.0", RELEASES_URL));
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), app);

    // Single `v` prefix is rendered alongside installed version and desktop action.
    harness.get_by_label("UPDATE AVAILABLE");
    harness.get_by_label("v0.2.0 (installed: v0.1.0)");
    harness.get_by_label("View Release");
    harness.get_by_label("Skip this version");
    harness.get_by_label("Dismiss");

    // Shortcuts and canvas tool switching keep working while the popup is visible.
    harness.get_by_label("Rect").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Rect (1 px) · 100% · Untitled · ");
    harness.get_by_label("UPDATE AVAILABLE");

    // Dismiss hides the popup without mutating canvas or history.
    harness.get_by_label("Dismiss").click();
    harness.run();
    assert!(!harness.state().has_update_popup());
    assert_eq!(harness.state().skipped_update_version(), None);
    harness.get_by_label("(-, -) · 800x600 · Rect (1 px) · 100% · Untitled · ");

    // Newer version notifies again; Skip this version persists and suppresses repeat alerts.
    assert!(harness.state_mut().notify_update_available(
        "0.1.0",
        "0.2.1",
        "Release 0.2.1",
        RELEASES_URL
    ));
    harness.run();
    harness.get_by_label("v0.2.1 (installed: v0.1.0)");
    harness.get_by_label("Skip this version").click();
    harness.run();
    assert!(!harness.state().has_update_popup());
    assert_eq!(harness.state().skipped_update_version(), Some("0.2.1"));
    assert!(!harness.state_mut().notify_update_available(
        "0.1.0",
        "v0.2.1",
        "Release 0.2.1",
        RELEASES_URL
    ));
}

#[test]
fn modals_hide_update_popup_without_discarding_and_text_draft_survives() {
    let mut app = PaintApp::new();
    assert!(app.notify_update_available("0.1.0", "0.2.0", "Release 0.2.0", RELEASES_URL));
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), app);

    // Open a Place Text draft while the popup is visible; About, Settings, and Dismiss preserve it.
    harness.get_by_label("Text").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Text (16 px) · 100% · Untitled · ");
    let pos = eframe::egui::pos2(320.0, 160.0);
    harness.event(eframe::egui::Event::PointerMoved(pos));
    harness.event(eframe::egui::Event::PointerButton {
        pos,
        button: eframe::egui::PointerButton::Primary,
        pressed: true,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    harness.run();
    harness.event(eframe::egui::Event::PointerButton {
        pos,
        button: eframe::egui::PointerButton::Primary,
        pressed: false,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    harness.event(eframe::egui::Event::Text("keep-me".to_owned()));
    harness.run();
    harness.get_by_label("Place Text");
    harness.get_by_label("UPDATE AVAILABLE");

    // Opening About hides the popup without discarding its state; closing restores it.
    harness.get_by_label("Help").click();
    harness.run();
    harness.get_by_label("About Crust").click();
    harness.run();
    assert!(harness.query_by_label("UPDATE AVAILABLE").is_none());
    assert!(harness.state().has_update_popup());
    harness.get_by_label("Close").click();
    harness.run();
    harness.get_by_label("UPDATE AVAILABLE");
    harness.get_by_label("Place Text");

    // Opening Settings also hides and restores the popup cleanly.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    assert!(harness.query_by_label("UPDATE AVAILABLE").is_none());
    assert!(harness.state().has_update_popup());
    let cancel_nodes: Vec<_> = harness.query_all_by_label("Cancel").collect();
    assert!(
        cancel_nodes
            .iter()
            .any(|n| n.accesskit_node().is_disabled())
    );
    let enabled_cancel = cancel_nodes
        .into_iter()
        .find(|n| !n.accesskit_node().is_disabled())
        .expect("Settings Cancel button enabled");
    enabled_cancel.click();
    harness.run();
    harness.get_by_label("UPDATE AVAILABLE");
    harness.get_by_label("Place Text");

    // Dismissing the popup preserves the unplaced text draft intact.
    harness.get_by_label("Dismiss").click();
    harness.run();
    assert!(!harness.state().has_update_popup());
    harness.get_by_label("Place Text");
    assert_eq!(
        harness
            .get_by_label("Text:")
            .accesskit_node()
            .value()
            .as_deref(),
        Some("keep-me")
    );
}

#[test]
fn reload_to_update_routes_dirty_canvas_through_confirm_unsaved() {
    let mut app = PaintApp::new();
    app.set_update_popup_web_mode(true);
    assert!(app.notify_update_available("0.1.0", "0.2.0", "Release 0.2.0", RELEASES_URL));
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), app);

    // Make the canvas dirty via Clear Canvas (or Edit -> Invert Colors).
    harness.get_by_label("Image").click();
    harness.run();
    harness.get_by_label("Invert Colors").click();
    harness.run();
    harness.get_by_label("Save (unsaved)");

    // Web-mode Reload to Update hides popup behind ConfirmUnsaved without discarding it.
    harness.get_by_label("Reload to Update").click();
    harness.run();
    assert!(harness.query_by_label("UPDATE AVAILABLE").is_none());
    assert!(harness.state().has_update_popup());
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Save");
    harness.get_by_label("Discard");
    harness.get_by_label("Cancel").click();
    harness.run();
    harness.get_by_label("Save (unsaved)");
    assert!(harness.state().has_update_popup());
    harness.get_by_label("UPDATE AVAILABLE");
    harness.get_by_label("Reload to Update");
}

#[test]
fn settings_privacy_toggle_updates_auto_update_with_save_and_cancel() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    // Open Settings -> Privacy & Telemetry, toggle checkbox, then Cancel.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Privacy & Telemetry").click();
    harness.run();

    let cb_label = "Notify when a new version is available";
    assert_eq!(
        harness.get_by_label(cb_label).accesskit_node().toggled(),
        Some(Toggled::False)
    );
    harness.get_by_label(cb_label).click();
    harness.run();
    assert_eq!(
        harness.get_by_label(cb_label).accesskit_node().toggled(),
        Some(Toggled::True)
    );
    harness.get_by_label("Cancel").click();
    harness.run();

    // Reopen and confirm Cancel reverted the preference.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Privacy & Telemetry").click();
    harness.run();
    assert_eq!(
        harness.get_by_label(cb_label).accesskit_node().toggled(),
        Some(Toggled::False)
    );

    // Toggle on and Save; reopening shows it persisted.
    harness.get_by_label(cb_label).click();
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();

    harness.get_by_label("Help").click();
    harness.run();
    assert_eq!(
        harness
            .get_by_label("Auto-Update")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
}

#[test]
fn update_popup_renders_across_all_four_themes_and_aaa_targets() {
    let mut app = PaintApp::new();
    assert!(app.notify_update_available("0.1.0", "0.2.0", "Release 0.2.0", RELEASES_URL));
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), app);

    // Default theme: Dawn × Signalis.
    harness.get_by_label("UPDATE AVAILABLE");
    for label in ["View Release", "Skip this version", "Dismiss"] {
        assert_eq!(
            harness.get_by_label(label).accesskit_node().role(),
            Role::Button
        );
    }

    // Switch to Nocturne Forge and verify all popup controls render cleanly.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Interface").click();
    harness.run();
    harness.get_by_label("Nocturne Forge").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    harness.run_steps(2);
    harness.get_by_label("UPDATE AVAILABLE");
    for label in ["View Release", "Skip this version", "Dismiss"] {
        assert_eq!(
            harness.get_by_label(label).accesskit_node().role(),
            Role::Button
        );
    }

    // Enable WCAG AAA mode (A11y Dark) and save.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Accessibility").click();
    harness.run();
    harness
        .get_by_label("Accessible UI mode (WCAG AAA high contrast)")
        .click();
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();
    harness.run_steps(2);

    // All popup action buttons are labeled and meet >= 28x28 pt minimum target size.
    for label in ["View Release", "Skip this version", "Dismiss"] {
        let node = harness.get_by_label(label);
        assert_eq!(node.accesskit_node().role(), Role::Button);
        let rect = node.rect();
        assert!(
            rect.width() >= 27.5 && rect.height() >= 27.5,
            "expected >= 28x28 button '{label}' under AAA mode, got {rect:?}"
        );
    }

    // Focusing a button inside the popup works without crashing or hiding the popup.
    harness.get_by_label("Dismiss").focus();
    harness.run();
    assert!(harness.get_by_label("Dismiss").is_focused());
    assert!(harness.state().has_update_popup());

    // Switch polarity to A11y Light (AAA) and confirm popup buttons remain >= 28x28.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Accessibility").click();
    harness.run();
    harness.get_by_label("A11y Light (AAA)").click();
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();
    harness.run_steps(2);

    for label in ["View Release", "Skip this version", "Dismiss"] {
        let rect = harness.get_by_label(label).rect();
        assert!(
            rect.width() >= 27.5 && rect.height() >= 27.5,
            "expected >= 28x28 button '{label}' under A11y Light, got {rect:?}"
        );
    }
}
