use crust_core::{Canvas, Point, Tool};

use super::{small_state, unique_temp_path};
use crate::state::pixel_grid::PIXEL_GRID_MIN_ZOOM;
use crate::state::{ActiveModal, MAX_ZOOM, MIN_ZOOM, PointerButton, ShortcutCommand};

#[test]
fn pixel_grid_is_off_by_default_and_toggles_with_status() {
    let mut state = small_state(8, 8);
    assert!(!state.show_pixel_grid);

    state.toggle_pixel_grid();
    assert!(state.show_pixel_grid);
    assert_eq!(
        state.status_message,
        "Pixel grid on (zoom to 400%+ to show)"
    );

    state.toggle_pixel_grid();
    assert!(!state.show_pixel_grid);
    assert_eq!(state.status_message, "Pixel grid off");

    state.set_zoom(4.0);
    state.toggle_pixel_grid();
    assert!(state.show_pixel_grid);
    assert_eq!(state.status_message, "Pixel grid on");

    state.toggle_pixel_grid();
    assert!(!state.show_pixel_grid);
    assert_eq!(state.status_message, "Pixel grid off");

    state.preferences.pixel_grid_min_zoom = 2.0;
    state.set_zoom(1.0);
    state.toggle_pixel_grid();
    assert_eq!(
        state.status_message,
        "Pixel grid on (zoom to 200%+ to show)"
    );
    state.toggle_pixel_grid();
    state.set_zoom(2.0);
    state.toggle_pixel_grid();
    assert_eq!(state.status_message, "Pixel grid on");
}

#[test]
fn fractional_threshold_rounds_upward_so_advertised_zoom_shows_grid() {
    let mut state = small_state(8, 8);
    state.preferences.pixel_grid_min_zoom = 2.4;
    state.set_zoom(1.0);
    assert_eq!(state.pixel_grid_min_zoom_percent(), "240%");
    state.toggle_pixel_grid();
    assert!(!state.pixel_grid_visible());
    assert_eq!(
        state.status_message,
        "Pixel grid on (zoom to 240%+ to show)"
    );
    state.set_zoom(2.4);
    assert!(state.pixel_grid_visible());
    assert_eq!(state.status_message, "Pixel grid on");
    state.toggle_pixel_grid();

    state.preferences.pixel_grid_min_zoom = 4.001;
    state.set_zoom(4.0);
    state.toggle_pixel_grid();
    assert!(!state.pixel_grid_visible());
    assert_eq!(state.pixel_grid_min_zoom_percent(), "401%");
    assert_eq!(
        state.status_message,
        "Pixel grid on (zoom to 401%+ to show)"
    );
    assert_eq!(
        state.pixel_grid_menu_tooltip(),
        "Visible at 401%+ zoom (currently 400%)"
    );

    state.preferences.pixel_grid_min_zoom = 4.0;
    state.set_zoom(3.999);
    assert!(!state.pixel_grid_visible());
    assert_eq!(
        state.pixel_grid_menu_tooltip(),
        "Visible at 400%+ zoom (currently below 400%)"
    );
}

#[test]
fn active_grid_notice_refreshes_on_zoom_and_threshold_changes_only() {
    let mut state = small_state(8, 8);
    state.set_zoom(1.0);
    state.toggle_pixel_grid();
    assert_eq!(
        state.status_message,
        "Pixel grid on (zoom to 400%+ to show)"
    );

    state.zoom_in();
    assert!((state.zoom - 2.0).abs() < f32::EPSILON);
    assert_eq!(
        state.status_message,
        "Pixel grid on (zoom to 400%+ to show)"
    );

    state.zoom_in();
    assert!((state.zoom - 4.0).abs() < f32::EPSILON);
    assert_eq!(state.status_message, "Pixel grid on");

    state.zoom_out();
    assert!((state.zoom - 2.0).abs() < f32::EPSILON);
    assert_eq!(
        state.status_message,
        "Pixel grid on (zoom to 400%+ to show)"
    );

    state.set_zoom(4.0);
    assert_eq!(state.status_message, "Pixel grid on");
    state.reset_zoom();
    assert_eq!(
        state.status_message,
        "Pixel grid on (zoom to 400%+ to show)"
    );

    let mut prefs = state.preferences.clone();
    prefs.pixel_grid_default = true;
    prefs.pixel_grid_min_zoom = 2.0;
    state.apply_preferences(prefs.clone());
    assert_eq!(
        state.status_message,
        "Pixel grid on (zoom to 200%+ to show)"
    );

    prefs.pixel_grid_default = false;
    state.apply_preferences(prefs);
    assert_eq!(state.status_message, "Pixel grid off");

    state.status_message = "Saved".to_owned();
    state.set_zoom(4.0);
    state.zoom_in();
    state.zoom_out();
    state.reset_zoom();
    assert_eq!(state.status_message, "Saved");
}

#[test]
fn toggle_shortcut_dispatches_and_is_ignored_behind_a_modal() {
    let mut state = small_state(8, 8);
    state.handle_shortcut(ShortcutCommand::TogglePixelGrid);
    assert!(state.show_pixel_grid);

    state.open_new_modal();
    state.handle_shortcut(ShortcutCommand::TogglePixelGrid);
    assert!(state.show_pixel_grid);
    assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));
}

#[test]
fn pixel_grid_visibility_follows_the_400_percent_threshold() {
    assert!((PIXEL_GRID_MIN_ZOOM - 4.0).abs() < f32::EPSILON);
    let mut state = small_state(8, 8);
    for zoom in [MIN_ZOOM, 2.0, 4.0, 8.0, MAX_ZOOM] {
        state.set_zoom(zoom);
        assert!(!state.pixel_grid_visible(), "grid off at {zoom}");
    }

    state.toggle_pixel_grid();
    for (zoom, visible) in [
        (MIN_ZOOM, false),
        (2.0, false),
        (3.999, false),
        (4.0, true),
        (8.0, true),
        (MAX_ZOOM, true),
    ] {
        state.set_zoom(zoom);
        assert_eq!(state.pixel_grid_visible(), visible, "zoom {zoom}");
    }

    state.reset_zoom();
    state.zoom_in();
    assert!(!state.pixel_grid_visible());
    state.zoom_in();
    assert!(state.pixel_grid_visible());
    state.zoom_out();
    assert!(!state.pixel_grid_visible());
}

#[test]
fn toggling_the_grid_leaves_canvas_history_previews_and_png_untouched() {
    let mut state = small_state(8, 8);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.end_stroke();
    state.set_zoom(8.0);
    let canvas_before = state.canvas.as_rgba().to_vec();
    let display_before = state.display_rgba().to_vec();
    let undo_before = state.history.undo_len();
    let redo_before = state.history.redo_len();

    state.set_tool(Tool::Rect);
    state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    state.continue_stroke(Point::new(5, 5));
    let preview = state.display_rgba().to_vec();
    state.texture_dirty = false;
    state.toggle_pixel_grid();
    assert!(state.pixel_grid_visible());
    assert!(state.drag.is_some());
    assert!(!state.texture_dirty);
    assert_eq!(state.display_rgba(), preview.as_slice());
    state.cancel_stroke();

    state.set_tool(Tool::Text);
    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.toggle_pixel_grid();
    state.toggle_pixel_grid();
    assert!(state.text_entry.is_some());
    state.cancel_stroke();

    state.set_tool(Tool::Select);
    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.continue_stroke(Point::new(2, 2));
    state.end_stroke();
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.continue_stroke(Point::new(3, 3));
    state.end_stroke();
    let floating_preview = state.display_rgba().to_vec();
    state.toggle_pixel_grid();
    state.toggle_pixel_grid();
    assert!(
        state
            .selection
            .as_ref()
            .is_some_and(|s| s.floating.is_some())
    );
    assert_eq!(state.display_rgba(), floating_preview.as_slice());
    state.cancel_selection_or_drag();
    assert!(state.selection.is_none());

    assert!(state.show_pixel_grid);
    assert_eq!(state.canvas.as_rgba(), canvas_before.as_slice());
    assert_eq!(state.display_rgba(), display_before.as_slice());
    assert_eq!(state.history.undo_len(), undo_before);
    assert_eq!(state.history.redo_len(), redo_before);
    assert!(state.canvas.is_dirty());

    let path = unique_temp_path("pixel_grid");
    state.active_path = Some(path.clone());
    state.save();
    let loaded = Canvas::load_png(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(loaded.as_rgba(), canvas_before.as_slice());
}
