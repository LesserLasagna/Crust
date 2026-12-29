use crust_core::{Color, Point, Tool};

use super::super::{
    ActiveModal, PaintAppState, PointerButton, PreferencesStorage, ResizeHandle, SettingsSection,
    ShortcutCommand,
};
#[cfg(not(target_arch = "wasm32"))]
use super::unique_temp_path;
#[cfg(not(target_arch = "wasm32"))]
use crate::preferences::load_from_path;
use crate::preferences::{ChromeDensity, UserPreferences};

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
    state.set_max_texture_side(Some(8192));
    state.open_settings_modal();

    for mutate in [
        (|d: &mut super::super::SettingsDraft| d.width_text = "0".to_owned())
            as fn(&mut super::super::SettingsDraft),
        |d| d.height_text = "20000".to_owned(),
        |d| d.width_text = "16384".to_owned(),
        |d| {
            d.width_text = "8000".to_owned();
            d.height_text = "8000".to_owned();
        },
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
fn startup_recovers_persisted_canvas_exceeding_renderer_texture_limit() {
    // Huge 16384x16384 default is bounded before allocation (never allocates 1 GiB).
    let huge = UserPreferences {
        default_canvas_width: 16_384,
        default_canvas_height: 16_384,
        ..UserPreferences::default()
    };
    let bounded = PaintAppState::with_preferences(huge);
    assert_eq!(
        (bounded.canvas.width(), bounded.canvas.height()),
        (800, 600)
    );

    let oversized = UserPreferences {
        default_canvas_width: 16_384,
        default_canvas_height: 1,
        ..UserPreferences::default()
    };
    let mut state = PaintAppState::with_preferences(oversized);
    state.set_preferences_storage(PreferencesStorage::MemoryOnly);
    assert_eq!((state.canvas.width(), state.canvas.height()), (16_384, 1));

    // Renderer reports 8192 max texture side before first upload: canvas and stored defaults recover.
    state.set_max_texture_side(Some(8192));
    assert_eq!((state.canvas.width(), state.canvas.height()), (8192, 1));
    assert!(state.status_message.contains("8192"));

    // Saving an unrelated Privacy edit immediately after recovery succeeds cleanly.
    state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.telemetry_opt_in = false;
    }
    state.confirm_settings();
    assert_eq!(state.modal, ActiveModal::None);

    // A later GUI New document is NEVER overwritten by startup recovery.
    state.open_new_modal();
    if let ActiveModal::NewCanvas {
        width_text,
        height_text,
        ..
    } = &mut state.modal
    {
        *width_text = "10000".to_owned();
        *height_text = "1".to_owned();
    }
    state.confirm_new_canvas();
    state.set_max_texture_side(Some(8192));
    assert_eq!((state.canvas.width(), state.canvas.height()), (10_000, 1));
}

#[test]
fn settings_preserves_exact_grid_threshold_and_cancels_active_gestures() {
    let mut state = PaintAppState::new();
    state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.pixel_grid_default = true;
        draft.pixel_grid_min_zoom_text = "4.04".to_owned();
    }
    state.confirm_settings();
    state.set_zoom(4.0);
    assert!(!state.pixel_grid_visible());

    // Reopening and saving an unrelated preference preserves 4.04 exactly.
    state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.brush_size_text = "5".to_owned();
    }
    state.confirm_settings();
    assert!((state.preferences.pixel_grid_min_zoom - 4.04).abs() < 1e-5);
    assert!(!state.pixel_grid_visible());

    // Opening Settings during a resize drag cancels the resize cleanly.
    state.begin_canvas_resize(ResizeHandle::Right);
    assert!(state.resize_drag.is_some());
    state.open_settings_modal();
    assert!(state.resize_drag.is_none());
    state.close_modal();

    // Opening Settings during a shape drag cancels and marks texture dirty.
    state.set_tool(Tool::Rect);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.continue_stroke(Point::new(10, 10));
    state.texture_dirty = false;
    state.open_settings_modal();
    assert!(state.drag.is_none());
    assert!(state.texture_dirty);
    state.close_modal();

    // Opening Settings preserves an open Place Text draft cleanly.
    state.set_tool(Tool::Text);
    state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    state.set_text_entry_text("keep-me");
    state.open_settings_modal();
    assert_eq!(
        state.text_entry.as_ref().map(|e| e.text.as_str()),
        Some("keep-me")
    );
    state.close_modal();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn settings_save_applies_live_state_persists_and_respects_revoked_consent() {
    let dir = unique_temp_path("settings-prefs-dir");
    let path = dir.join("preferences.json");
    let _ = std::fs::remove_dir_all(&dir);

    let mut state = PaintAppState::with_preferences(UserPreferences::default());
    state.set_preferences_storage(PreferencesStorage::File(path.clone()));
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

    // Two-instance race: both load telemetry_opt_in=true; instance A revokes consent;
    // instance B changes only brush size and must NOT restore revoked consent.
    let loaded_a = load_from_path(&path);
    let loaded_b = load_from_path(&path);
    assert!(loaded_a.telemetry_opt_in);
    let mut inst_a = PaintAppState::with_preferences(loaded_a);
    inst_a.set_preferences_storage(PreferencesStorage::File(path.clone()));
    let mut inst_b = PaintAppState::with_preferences(loaded_b);
    inst_b.set_preferences_storage(PreferencesStorage::File(path.clone()));

    inst_a.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut inst_a.modal {
        draft.telemetry_opt_in = false;
    }
    inst_a.confirm_settings();
    assert!(!load_from_path(&path).telemetry_opt_in);

    inst_b.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut inst_b.modal {
        draft.brush_size_text = "10".to_owned();
    }
    inst_b.confirm_settings();
    let after_b = load_from_path(&path);
    assert_eq!(after_b.default_brush_size, 10);
    assert!(!after_b.telemetry_opt_in);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_does_not_clobber_active_document_modal() {
    let mut state = PaintAppState::new();
    state.open_new_modal();
    state.open_settings_modal();
    assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn opt_out_that_failed_to_persist_survives_the_next_successful_save() {
    let base = unique_temp_path("crust-consent-retry");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let stored = base.join("preferences.json");
    let consenting = UserPreferences {
        telemetry_opt_in: true,
        ..UserPreferences::default()
    };
    crate::preferences::save_to_path(&stored, &consenting).unwrap();
    // A regular file where the config directory should be makes every save fail.
    let blocker = base.join("blocker");
    std::fs::write(&blocker, "x").unwrap();

    let mut state = PaintAppState::with_preferences(load_from_path(&stored));
    state.set_preferences_storage(PreferencesStorage::File(blocker.join("preferences.json")));
    state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.telemetry_opt_in = false;
    }
    state.confirm_settings();
    assert!(state.status_message.contains("not persisted"));
    assert!(!state.preferences.telemetry_opt_in);
    assert!(state.telemetry_opt_out_unsaved);

    // A second failed save of unrelated edits keeps the opt-out pending.
    state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.brush_size_text = "3".to_owned();
    }
    state.confirm_settings();
    assert!(state.telemetry_opt_out_unsaved);
    assert!(!state.preferences.telemetry_opt_in);

    // Storage works again and still holds the old consent; an unrelated edit must
    // write the opt-out instead of restoring the stored opt-in.
    state.set_preferences_storage(PreferencesStorage::File(stored.clone()));
    state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.brush_size_text = "7".to_owned();
    }
    state.confirm_settings();
    assert_eq!(state.status_message, "Saved settings");
    let saved = load_from_path(&stored);
    assert_eq!(saved.default_brush_size, 7);
    assert!(!saved.telemetry_opt_in);
    assert!(!state.telemetry_opt_out_unsaved);

    // A failed opt-in is never replayed: a newer stored revocation wins on the next save.
    crate::preferences::save_to_path(&stored, &consenting).unwrap();
    let mut late = PaintAppState::with_preferences(UserPreferences::default());
    late.set_preferences_storage(PreferencesStorage::File(blocker.join("preferences.json")));
    late.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut late.modal {
        draft.telemetry_opt_in = true;
    }
    late.confirm_settings();
    assert!(late.preferences.telemetry_opt_in);
    assert!(!late.telemetry_opt_out_unsaved);
    crate::preferences::save_to_path(&stored, &UserPreferences::default()).unwrap();
    late.set_preferences_storage(PreferencesStorage::File(stored.clone()));
    late.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut late.modal {
        draft.brush_size_text = "9".to_owned();
    }
    late.confirm_settings();
    assert!(!load_from_path(&stored).telemetry_opt_in);
    assert!(!late.preferences.telemetry_opt_in);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn stored_default_dimensions_above_the_texture_limit_do_not_block_unrelated_saves() {
    let mut state = PaintAppState::new();
    state.apply_preferences(UserPreferences {
        default_canvas_width: 4096,
        default_canvas_height: 600,
        ..UserPreferences::default()
    });
    state.set_max_texture_side(Some(2048));

    // Unrelated edit: the untouched stored dimensions are not re-validated.
    state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.brush_size_text = "5".to_owned();
    }
    state.confirm_settings();
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.preferences.default_brush_size, 5);
    assert_eq!(state.preferences.default_canvas_width, 4096);

    // Editing the dimensions applies the renderer limit again.
    state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.width_text = "4000".to_owned();
    }
    state.confirm_settings();
    assert!(matches!(
        &state.modal,
        ActiveModal::Settings(draft) if draft.error.as_deref().is_some_and(|e| e.contains("texture limit"))
    ));

    // The startup memory budget is checked even for untouched stored dimensions.
    let mut huge = PaintAppState::new();
    huge.apply_preferences(UserPreferences {
        default_canvas_width: 16384,
        default_canvas_height: 16384,
        ..UserPreferences::default()
    });
    huge.open_settings_modal();
    huge.confirm_settings();
    assert!(matches!(
        &huge.modal,
        ActiveModal::Settings(draft) if draft.error.as_deref().is_some_and(|e| e.contains("64 MiB"))
    ));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn set_auto_update_preserves_newer_telemetry_revocation() {
    let base = unique_temp_path("auto_update_revocation");
    std::fs::create_dir_all(&base).unwrap();
    let stored = base.join("preferences.json");

    let consenting = UserPreferences {
        telemetry_opt_in: true,
        ..UserPreferences::default()
    };
    crate::preferences::save_to_path(&stored, &consenting).unwrap();

    let mut first = PaintAppState::with_preferences(load_from_path(&stored));
    first.set_preferences_storage(PreferencesStorage::File(stored.clone()));
    let mut second = PaintAppState::with_preferences(load_from_path(&stored));
    second.set_preferences_storage(PreferencesStorage::File(stored.clone()));

    // Instance 2 revokes telemetry opt-in and persists it.
    second.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut second.modal {
        draft.telemetry_opt_in = false;
    }
    second.confirm_settings();
    assert!(!load_from_path(&stored).telemetry_opt_in);

    // Instance 1 toggles Auto-Update without clobbering Instance 2's revocation.
    first.set_auto_update(true);
    let after = load_from_path(&stored);
    assert!(after.auto_update);
    assert!(!after.telemetry_opt_in);
    assert!(!first.preferences.telemetry_opt_in);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn confirm_settings_preserves_newer_auto_update_opt_out() {
    let base = unique_temp_path("confirm_settings_auto_update_opt_out");
    std::fs::create_dir_all(&base).unwrap();
    let stored = base.join("preferences.json");

    let initial = UserPreferences {
        auto_update: true,
        ..UserPreferences::default()
    };
    crate::preferences::save_to_path(&stored, &initial).unwrap();

    let mut first = PaintAppState::with_preferences(load_from_path(&stored));
    first.set_preferences_storage(PreferencesStorage::File(stored.clone()));
    let mut second = PaintAppState::with_preferences(load_from_path(&stored));
    second.set_preferences_storage(PreferencesStorage::File(stored.clone()));

    // Instance 1 disables Auto-Update.
    first.set_auto_update(false);
    assert!(!load_from_path(&stored).auto_update);

    // Instance 2 saves an unrelated Settings change; Auto-Update must stay false.
    second.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut second.modal {
        draft.brush_size_text = "6".to_owned();
    }
    second.confirm_settings();
    let after = load_from_path(&stored);
    assert_eq!(after.default_brush_size, 6);
    assert!(!after.auto_update);
    assert!(!second.preferences.auto_update);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn workspace_layout_roundtrips_defaults_when_omitted_and_resets() {
    use crate::preferences::WorkspaceLayout;

    // Omitted v1 JSON field defaults cleanly to ContextualSidebar.
    let omitted = r#"{"version": 1, "interface": {"chrome_density": "compact"}}"#;
    let parsed_omitted = UserPreferences::from_json_str(omitted);
    assert_eq!(
        parsed_omitted.workspace_layout,
        WorkspaceLayout::ContextualSidebar
    );
    assert_eq!(parsed_omitted.chrome_density, ChromeDensity::Compact);

    // Round-trip SlimRailTopStrip via JSON.
    let custom = UserPreferences {
        workspace_layout: WorkspaceLayout::SlimRailTopStrip,
        ..UserPreferences::default()
    };
    let json = custom.to_json_string();
    assert!(json.contains("\"workspace_layout\": \"slim_rail_top_strip\""));
    let reloaded = UserPreferences::from_json_str(&json);
    assert_eq!(reloaded.workspace_layout, WorkspaceLayout::SlimRailTopStrip);

    // Reset Defaults in Settings draft restores ContextualSidebar.
    let mut state = PaintAppState::new();
    state.apply_preferences(custom);
    state.open_settings_modal();
    if let ActiveModal::Settings(draft) = &state.modal {
        assert_eq!(draft.workspace_layout, WorkspaceLayout::SlimRailTopStrip);
    }
    state.reset_settings_draft_to_defaults();
    if let ActiveModal::Settings(draft) = &state.modal {
        assert_eq!(draft.workspace_layout, WorkspaceLayout::ContextualSidebar);
    }
    state.confirm_settings();
    assert_eq!(
        state.preferences.workspace_layout,
        WorkspaceLayout::ContextualSidebar
    );
}

#[test]
fn reset_colors_restores_black_and_white_and_syncs_open_text_entry() {
    let mut state = PaintAppState::new();
    state.set_primary_color(Color::RED);
    state.set_secondary_color(Color::BLUE);
    state.set_tool(Tool::Text);
    state.begin_text_entry(Point::new(10, 10), PointerButton::Primary);
    state.texture_dirty = false;

    state.reset_colors();
    assert_eq!(state.primary_color, Color::BLACK);
    assert_eq!(state.secondary_color, Color::WHITE);
    assert!(state.texture_dirty);
    assert_eq!(
        state.text_entry.as_ref().map(|e| e.color),
        Some(Color::BLACK)
    );

    // Calling reset_colors again when already B/W leaves texture_dirty unchanged.
    state.texture_dirty = false;
    state.reset_colors();
    assert!(!state.texture_dirty);
}

#[test]
fn a11y_themes_and_accessibility_json_roundtrip_and_defaults() {
    use crate::preferences::{AccessibilityConfig, UiTheme};

    // Omitted v1 JSON fields default all accessibility toggles to false.
    let omitted = r#"{"version": 1, "interface": {"theme": "dawn_signalis"}}"#;
    let parsed = UserPreferences::from_json_str(omitted);
    assert_eq!(parsed.theme, UiTheme::DawnSignalis);
    assert!(!parsed.accessible_ui_mode);
    assert!(!parsed.readable_sans_font);
    assert!(!parsed.large_targets);
    assert!(!parsed.strong_focus_and_reduced_flash);
    assert_eq!(
        parsed.effective_accessibility(),
        AccessibilityConfig::default()
    );

    // Round-trip A11yDark and A11yLight + accessibility flags.
    for (theme, expected_str) in [
        (UiTheme::A11yDark, "a11y_dark"),
        (UiTheme::A11yLight, "a11y_light"),
    ] {
        let prefs = UserPreferences {
            theme,
            accessible_ui_mode: true,
            readable_sans_font: true,
            large_targets: true,
            strong_focus_and_reduced_flash: true,
            ..UserPreferences::default()
        };
        assert!(theme.is_a11y());
        let json = prefs.to_json_string();
        assert!(json.contains(&format!("\"theme\": \"{expected_str}\"")));
        assert!(json.contains("\"accessibility\""));
        let reloaded = UserPreferences::from_json_str(&json);
        assert_eq!(reloaded.theme, theme);
        assert!(reloaded.accessible_ui_mode);
        assert!(reloaded.readable_sans_font);
        assert!(reloaded.large_targets);
        assert!(reloaded.strong_focus_and_reduced_flash);
    }

    // Master toggle ORs with granular flags.
    let master_only = UserPreferences {
        accessible_ui_mode: true,
        ..UserPreferences::default()
    };
    let eff = master_only.effective_accessibility();
    assert!(eff.readable_sans && eff.large_targets && eff.strong_focus_and_reduced_flash);
}

#[test]
fn accessibility_master_toggle_couples_flags_and_reset_clears_them() {
    use crate::preferences::UiTheme;
    use crate::state::SettingsSection;

    let mut state = PaintAppState::new();
    state.open_settings_modal();
    state.set_settings_section(SettingsSection::Accessibility);
    if let ActiveModal::Settings(draft) = &mut state.modal {
        assert_eq!(draft.theme, UiTheme::DawnSignalis);
        draft.set_accessible_ui_mode(true);
        assert_eq!(draft.theme, UiTheme::A11yDark);
        assert!(draft.readable_sans_font);
        assert!(draft.large_targets);
        assert!(draft.strong_focus_and_reduced_flash);

        // Switching polarity stays AAA when toggling master off reverts to DawnSignalis.
        draft.theme = UiTheme::A11yLight;
        draft.set_accessible_ui_mode(false);
        assert_eq!(draft.theme, UiTheme::DawnSignalis);
        assert!(!draft.readable_sans_font);
        assert!(!draft.large_targets);
        assert!(!draft.strong_focus_and_reduced_flash);

        draft.set_accessible_ui_mode(true);
    }
    state.confirm_settings();
    assert_eq!(state.preferences.theme, UiTheme::A11yDark);
    assert!(state.preferences.accessible_ui_mode);

    // Reset Defaults restores DawnSignalis and clears all accessibility toggles.
    state.open_settings_modal();
    state.reset_settings_draft_to_defaults();
    if let ActiveModal::Settings(draft) = &state.modal {
        assert_eq!(draft.theme, UiTheme::DawnSignalis);
        assert!(!draft.accessible_ui_mode);
        assert!(!draft.readable_sans_font);
        assert!(!draft.large_targets);
        assert!(!draft.strong_focus_and_reduced_flash);
    }
    state.confirm_settings();
    assert_eq!(state.preferences.theme, UiTheme::DawnSignalis);
    assert!(!state.preferences.accessible_ui_mode);
}

#[test]
fn selecting_standard_theme_clears_accessible_ui_mode_and_persists() {
    use crate::preferences::UiTheme;
    use crate::state::SettingsSection;

    let mut state = PaintAppState::new();
    state.open_settings_modal();
    state.set_settings_section(SettingsSection::Accessibility);
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.set_accessible_ui_mode(true);
        assert_eq!(draft.theme, UiTheme::A11yDark);
    }
    state.set_settings_section(SettingsSection::Interface);
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.set_theme(UiTheme::DawnSignalis);
        assert!(!draft.accessible_ui_mode);
        assert_eq!(draft.theme, UiTheme::DawnSignalis);
    }
    state.confirm_settings();
    let json = state.preferences.to_json_string();
    let reloaded = UserPreferences::from_json_str(&json);
    assert_eq!(reloaded.theme, UiTheme::DawnSignalis);
    assert!(!reloaded.accessible_ui_mode);

    // Corrupt/contradictory JSON pairing accessible_ui_mode=true with a non-AAA theme
    // sanitizes cleanly to accessible_ui_mode=false.
    let inconsistent = r#"{
        "version": 1,
        "interface": { "theme": "nocturne_forge" },
        "accessibility": { "accessible_ui_mode": true }
    }"#;
    let sanitized = UserPreferences::from_json_str(inconsistent);
    assert_eq!(sanitized.theme, UiTheme::NocturneForge);
    assert!(!sanitized.accessible_ui_mode);
}

#[test]
fn settings_draft_auto_update_save_cancel_and_preserves_skipped_version() {
    let mut state = PaintAppState::new();
    state.apply_preferences(UserPreferences {
        auto_update: false,
        skipped_update_version: Some("0.2.0".to_owned()),
        ..UserPreferences::default()
    });

    // Cancel discards auto_update draft change and keeps skipped_update_version.
    state.open_settings_modal();
    state.set_settings_section(SettingsSection::Privacy);
    if let ActiveModal::Settings(draft) = &mut state.modal {
        assert!(!draft.auto_update);
        draft.auto_update = true;
    }
    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert!(!state.preferences.auto_update);
    assert_eq!(
        state.preferences.skipped_update_version.as_deref(),
        Some("0.2.0")
    );

    // Save applies auto_update and preserves skipped_update_version.
    state.open_settings_modal();
    state.set_settings_section(SettingsSection::Privacy);
    if let ActiveModal::Settings(draft) = &mut state.modal {
        draft.auto_update = true;
    }
    state.confirm_settings();
    assert!(state.preferences.auto_update);
    assert_eq!(
        state.preferences.skipped_update_version.as_deref(),
        Some("0.2.0")
    );
}

#[test]
fn versions_match_for_suppression_handles_semver_and_fallback() {
    use super::super::updates::versions_match_for_suppression;

    assert!(versions_match_for_suppression("0.2.0", "0.2.0"));
    assert!(versions_match_for_suppression("v0.2.0", "0.2.0"));
    assert!(versions_match_for_suppression("0.2.0", "v0.2.0"));
    assert!(versions_match_for_suppression("0.1.9", "0.2.0"));
    assert!(versions_match_for_suppression("0.2.0-rc.1", "0.2.0"));
    assert!(!versions_match_for_suppression("0.2.1", "0.2.0"));
    assert!(!versions_match_for_suppression("0.2.0", "0.2.0-rc.1"));
    assert!(versions_match_for_suppression("custom-a", "custom-a"));
    assert!(!versions_match_for_suppression("custom-b", "custom-a"));
    assert!(!versions_match_for_suppression("", ""));
}

#[test]
fn update_popup_dismiss_is_session_only_and_skip_uses_semver_suppression() {
    use crate::updates::{RELEASES_URL, UpdateCheckState};

    let set_available = |state: &mut PaintAppState, latest: &str| {
        state.update_check = UpdateCheckState::UpdateAvailable {
            current: "0.1.0".to_owned(),
            latest: latest.to_owned(),
            tag_name: format!("v{latest}"),
            release_name: format!("Crust {latest}"),
            release_url: RELEASES_URL.to_owned(),
            notes_excerpt: Some("Notes".to_owned()),
        };
    };

    let mut state = PaintAppState::new();
    // Popup never mutates modal, text_entry, selection, canvas, or history.
    state.set_tool(Tool::Text);
    state.begin_text_entry(Point::new(4, 4), PointerButton::Primary);
    state.set_text_entry_text("draft");
    let before_canvas = state.canvas.clone();
    let before_undo = state.history.undo_len();

    set_available(&mut state, "0.2.0");
    assert!(state.show_update_popup_from_check());
    assert_eq!(
        state.update_popup.as_ref().map(|p| p.latest.as_str()),
        Some("0.2.0")
    );
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(
        state.text_entry.as_ref().map(|e| e.text.as_str()),
        Some("draft")
    );
    assert_eq!(state.selection, None);
    assert_eq!(state.canvas, before_canvas);
    assert_eq!(state.history.undo_len(), before_undo);

    // Dismissing hides for this session only (preferences unchanged).
    state.dismiss_update_popup();
    assert!(state.update_popup.is_none());
    assert_eq!(state.preferences.skipped_update_version, None);
    assert!(!state.show_update_popup_from_check());
    set_available(&mut state, "v0.2.0");
    assert!(!state.show_update_popup_from_check());

    // Newer SemVer notifies again even after dismissing 0.2.0.
    set_available(&mut state, "0.2.1");
    assert!(state.show_update_popup_from_check());
    assert_eq!(
        state.update_popup.as_ref().map(|p| p.latest.as_str()),
        Some("0.2.1")
    );

    // Skipping persists skipped_update_version and clears popup.
    state.skip_update_popup_version();
    assert!(state.update_popup.is_none());
    assert_eq!(
        state.preferences.skipped_update_version.as_deref(),
        Some("0.2.1")
    );
    assert!(!state.show_update_popup_from_check());
    set_available(&mut state, "0.2.0");
    assert!(!state.show_update_popup_from_check());
    set_available(&mut state, "0.2.2");
    assert!(state.show_update_popup_from_check());

    // Clearing skipped version allows 0.2.1 to notify again.
    state.clear_skipped_update_version();
    assert_eq!(state.preferences.skipped_update_version, None);
    state.update_popup = None;
    set_available(&mut state, "0.2.1");
    assert!(!state.is_update_version_suppressed("0.2.1"));
}

#[test]
fn skip_update_popup_version_surfaces_status_when_version_cannot_be_saved() {
    use crate::updates::{RELEASES_URL, UpdateCheckState};

    let mut state = PaintAppState::new();
    state.update_check = UpdateCheckState::UpdateAvailable {
        current: "0.1.0".to_owned(),
        latest: "0.2.0\n1".to_owned(),
        tag_name: "v0.2.0".to_owned(),
        release_name: "Crust 0.2.0".to_owned(),
        release_url: RELEASES_URL.to_owned(),
        notes_excerpt: None,
    };
    assert!(state.show_update_popup_from_check());
    state.skip_update_popup_version();
    assert!(state.update_popup.is_none());
    assert_eq!(state.preferences.skipped_update_version, None);
    assert!(state.is_update_version_suppressed("0.2.0\n1"));
    assert_eq!(
        state.status_message,
        "Update dismissed for this session (version label could not be saved)"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn skip_and_clear_update_version_preserve_revoked_telemetry_and_auto_update() {
    use crate::updates::{RELEASES_URL, UpdateCheckState};

    let base = unique_temp_path("skip_version_revocation");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let stored = base.join("preferences.json");

    let initial = UserPreferences {
        telemetry_opt_in: true,
        auto_update: true,
        ..UserPreferences::default()
    };
    crate::preferences::save_to_path(&stored, &initial).unwrap();

    let mut inst_a = PaintAppState::with_preferences(load_from_path(&stored));
    inst_a.set_preferences_storage(PreferencesStorage::File(stored.clone()));
    let mut inst_b = PaintAppState::with_preferences(load_from_path(&stored));
    inst_b.set_preferences_storage(PreferencesStorage::File(stored.clone()));

    // Instance B revokes telemetry and disables auto_update.
    inst_b.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut inst_b.modal {
        draft.telemetry_opt_in = false;
        draft.auto_update = false;
    }
    inst_b.confirm_settings();

    // Instance A skips v0.2.0; must NOT revert Instance B's revocations.
    inst_a.update_check = UpdateCheckState::UpdateAvailable {
        current: "0.1.0".to_owned(),
        latest: "0.2.0".to_owned(),
        tag_name: "v0.2.0".to_owned(),
        release_name: "v0.2.0".to_owned(),
        release_url: RELEASES_URL.to_owned(),
        notes_excerpt: None,
    };
    assert!(inst_a.show_update_popup_from_check());
    inst_a.skip_update_popup_version();

    let after_skip = load_from_path(&stored);
    assert_eq!(after_skip.skipped_update_version.as_deref(), Some("0.2.0"));
    assert!(!after_skip.telemetry_opt_in);
    assert!(!after_skip.auto_update);

    // Instance B saves an unrelated brush edit; skipped_update_version stays preserved.
    inst_b.open_settings_modal();
    if let ActiveModal::Settings(draft) = &mut inst_b.modal {
        draft.brush_size_text = "9".to_owned();
    }
    inst_b.confirm_settings();
    let after_unrelated = load_from_path(&stored);
    assert_eq!(after_unrelated.default_brush_size, 9);
    assert_eq!(
        after_unrelated.skipped_update_version.as_deref(),
        Some("0.2.0")
    );
    assert!(!after_unrelated.telemetry_opt_in);
    assert!(!after_unrelated.auto_update);

    // Instance A clears skipped version; revocations stay intact.
    inst_a.clear_skipped_update_version();
    let after_clear = load_from_path(&stored);
    assert_eq!(after_clear.skipped_update_version, None);
    assert!(!after_clear.telemetry_opt_in);
    assert!(!after_clear.auto_update);

    let _ = std::fs::remove_dir_all(&base);
}
