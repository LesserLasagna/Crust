use crust_core::{Color, Tool};

use super::super::{
    ActiveModal, PaintAppState, PreferencesStorage, SettingsSection, ShortcutCommand,
};
use super::unique_temp_path;
use crate::preferences::{ChromeDensity, UserPreferences, load_from_path};

#[test]
fn settings_shortcut_opens_switches_sections_and_escape_discards_edits() {
    let mut state = PaintAppState::new();
    state.handle_shortcut(ShortcutCommand::OpenSettings);
    assert!(matches!(state.modal, ActiveModal::Settings(_)));

    // Canvas shortcuts are ignored while Settings is open.
    state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Fill));
    assert_eq!(state.tool, Tool::Pencil);

    // Switching tabs updates the draft section without losing edits.
    state.set_settings_section(SettingsSection::History);
    if let ActiveModal::Settings(draft) = &mut state.modal {
        assert_eq!(draft.section, SettingsSection::History);
        draft.history_limit_text = "128".to_owned();
        draft.brush_size_text = "12".to_owned();
    }
    state.set_settings_section(SettingsSection::Privacy);
    if let ActiveModal::Settings(draft) = &mut state.modal {
        assert_eq!(draft.section, SettingsSection::Privacy);
        draft.telemetry_opt_in = true;
    }

    // Escape closes Settings without applying unsaved edits.
    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.preferences, UserPreferences::default());
    assert_eq!(state.style.size, 1);
    assert_eq!(state.history.max_snapshots(), 50);
}

#[test]
fn settings_validation_rejects_bad_fields_and_reset_defaults_restores_draft() {
    let mut state = PaintAppState::new();
    state.open_settings_modal();

    for mutate in [
        (|d: &mut super::super::SettingsDraft| d.width_text = "0".to_owned())
            as fn(&mut super::super::SettingsDraft),
        |d| d.height_text = "20000".to_owned(),
        |d| d.background_hex_text = "not-a-color".to_owned(),
        |d| d.brush_size_text = "0".to_owned(),
        |d| d.brush_size_text = "65".to_owned(),
        |d| d.pixel_grid_min_zoom_text = "1.5".to_owned(),
        |d| d.pixel_grid_min_zoom_text = "NaN".to_owned(),
        |d| d.history_limit_text = "0".to_owned(),
        |d| d.history_limit_text = "999".to_owned(),
    ] {
        state.reset_settings_draft_to_defaults();
        if let ActiveModal::Settings(draft) = &mut state.modal {
            mutate(draft);
        }
        state.confirm_settings();
        assert!(
            matches!(state.modal, ActiveModal::Settings(ref d) if d.error.is_some()),
            "expected inline validation error"
        );
        assert_eq!(state.preferences, UserPreferences::default());
    }

    // Reset Defaults clears any error and restores default field text.
    state.reset_settings_draft_to_defaults();
    if let ActiveModal::Settings(draft) = &state.modal {
        assert!(draft.error.is_none());
        assert_eq!(draft.width_text, "800");
        assert_eq!(draft.history_limit_text, "50");
    } else {
        panic!("expected Settings modal to remain open");
    }
}

#[test]
fn settings_save_applies_live_state_and_persists_round_trip() {
    let path = unique_temp_path("settings-prefs.json");
    let _ = std::fs::remove_file(&path);

    let mut state = PaintAppState::with_preferences(
        UserPreferences::default(),
        PreferencesStorage::File(path.clone()),
    );
    state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.width_text = "320".to_owned();
        draft.height_text = "240".to_owned();
        draft.background_hex_text = "#131726".to_owned();
        draft.brush_size_text = "6".to_owned();
        draft.pixel_grid_default = true;
        draft.pixel_grid_min_zoom_text = "2.0".to_owned();
        draft.history_limit_text = "16".to_owned();
        draft.chrome_density = ChromeDensity::Compact;
        draft.show_shortcut_hints = false;
        draft.telemetry_opt_in = true;
    }
    state.confirm_settings();
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.status_message, "Saved settings");
    assert_eq!(state.style.size, 6);
    assert!(state.show_pixel_grid);
    assert_eq!(state.history.max_snapshots(), 16);

    // Custom pixel grid threshold (2.0x) takes effect immediately.
    state.set_zoom(2.0);
    assert!(state.pixel_grid_visible());
    state.set_zoom(1.0);
    assert!(!state.pixel_grid_visible());

    // New Canvas pre-fills configured default dimensions and background color.
    state.open_new_modal();
    assert_eq!(
        state.modal,
        ActiveModal::NewCanvas {
            width_text: "320".to_owned(),
            height_text: "240".to_owned(),
            error: None,
        }
    );
    state.confirm_new_canvas();
    assert_eq!(state.canvas.width(), 320);
    assert_eq!(state.canvas.height(), 240);
    assert_eq!(
        state.canvas.get_pixel(0, 0),
        Some(Color::rgb(0x13, 0x17, 0x26))
    );

    // Reloading from disk into a fresh PaintAppState restores exact preferences.
    let reloaded_prefs = load_from_path(&path);
    let fresh = PaintAppState::with_preferences(reloaded_prefs, PreferencesStorage::MemoryOnly);
    assert_eq!(fresh.canvas.width(), 320);
    assert_eq!(fresh.canvas.height(), 240);
    assert_eq!(
        fresh.canvas.get_pixel(0, 0),
        Some(Color::rgb(0x13, 0x17, 0x26))
    );
    assert_eq!(fresh.style.size, 6);
    assert!(fresh.show_pixel_grid);
    assert_eq!(fresh.history.max_snapshots(), 16);
    assert_eq!(fresh.preferences.chrome_density, ChromeDensity::Compact);
    assert!(!fresh.preferences.show_shortcut_hints);
    assert!(fresh.preferences.telemetry_opt_in);

    let _ = std::fs::remove_file(&path);
}

#[test]
fn settings_does_not_clobber_active_document_modal() {
    let mut state = PaintAppState::new();
    state.open_new_modal();
    state.open_settings_modal();
    assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));
}
