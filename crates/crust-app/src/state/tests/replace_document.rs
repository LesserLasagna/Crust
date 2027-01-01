use std::fs;

use crust_core::{Canvas, Color, Point, SelectionRect, ShapeKind, Tool};

use super::{small_state, unique_temp_path};
use crate::state::{
    ActiveModal, ActiveSelection, DragState, PendingAction, PointerButton, ResizeHandle,
    SelectionResizeHandle, WebFileIntent,
};

fn seed_all_transients(state: &mut crate::state::PaintAppState) {
    // Dirty canvas with undo history and a history_flash (created via undo on a stroke).
    state.set_tool(Tool::Pencil);
    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.end_stroke();
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.end_stroke();
    assert!(state.undo());
    assert!(state.history.can_undo());
    assert!(state.history_flash.is_some());

    // Selection + floating lift + active selection_resize_drag.
    state.selection = Some(ActiveSelection {
        bounds: SelectionRect {
            x: 0,
            y: 0,
            width: 2,
            height: 2,
        },
        floating: None,
    });
    state.begin_selection_resize(SelectionResizeHandle::SouthEast);
    state.update_selection_resize(4.0, 4.0, false);
    assert!(state.selection_resize_drag.is_some());

    // Text entry + active shape preview drag + active canvas resize_drag (with changed preview dims).
    // Assign tool directly so set_tool does not commit/clear the floating selection above.
    state.tool = Tool::Text;
    state.begin_text_entry(Point::new(2, 2), PointerButton::Primary);
    assert!(state.text_entry.is_some());
    state.drag = Some(DragState::Shape {
        kind: ShapeKind::Rect,
        start: Point::new(0, 0),
        current: Point::new(3, 3),
        color: Color::RED,
    });
    state.resize_drag = Some(crate::state::CanvasResizeDrag {
        handle: ResizeHandle::BottomRight,
        preview_width: 25,
        preview_height: 19,
    });

    // Deferred flags and open modal.
    state.startup_canvas_pending_limit_check = true;
    state.pending_after_save = Some(PendingAction::NewCanvas);
    state.pending_dropped_file = Some(("drop.png".to_owned(), vec![1, 2, 3]));
    state.texture_dirty = false;
    state.modal = ActiveModal::OpenPath {
        path_text: String::new(),
        error: None,
    };

    assert!(
        state
            .selection
            .as_ref()
            .and_then(|s| s.floating.as_ref())
            .is_some()
    );
    assert!(state.selection_resize_drag.is_some());
    assert!(state.drag.is_some());
    assert!(state.resize_drag.is_some());
    assert!(state.text_entry.is_some());
    assert!(state.history_flash.is_some());
}

fn assert_releases_are_noop(
    state: &mut crate::state::PaintAppState,
    expected_w: u32,
    expected_h: u32,
) {
    state.texture_dirty = false;
    let before = state.canvas.as_rgba().to_vec();
    state.end_stroke();
    state.commit_canvas_resize();
    state.commit_selection_resize();
    assert_eq!(state.canvas.width(), expected_w);
    assert_eq!(state.canvas.height(), expected_h);
    assert_eq!(state.canvas.as_rgba(), before.as_slice());
    assert!(!state.canvas.is_dirty());
    assert!(!state.history.can_undo());
    assert!(!state.texture_dirty);
}

fn assert_transients_cleared_and_releases_are_noop(
    state: &mut crate::state::PaintAppState,
    expected_gen: u64,
    expected_w: u32,
    expected_h: u32,
    expected_fill: Color,
    expected_status: &str,
) {
    assert_eq!(state.document_generation, expected_gen);
    assert_eq!(state.canvas.width(), expected_w);
    assert_eq!(state.canvas.height(), expected_h);
    assert!(!state.canvas.is_dirty());
    let max_x = i32::try_from(expected_w - 1).unwrap();
    let max_y = i32::try_from(expected_h - 1).unwrap();
    assert_eq!(state.canvas.get_pixel(0, 0), Some(expected_fill));
    assert_eq!(state.canvas.get_pixel(max_x, max_y), Some(expected_fill));
    assert!(!state.history.can_undo());
    assert!(!state.history.can_redo());
    assert!(!state.startup_canvas_pending_limit_check);
    assert!(state.drag.is_none());
    assert!(state.resize_drag.is_none());
    assert!(state.selection_resize_drag.is_none());
    assert!(state.selection.is_none());
    assert!(state.text_entry.is_none());
    assert!(state.history_flash.is_none());
    assert!(state.pending_after_save.is_none());
    assert!(state.pending_dropped_file.is_none());
    assert!(state.texture_dirty);
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(
        state.take_web_intent(),
        Some(WebFileIntent::ClearRetainedHandle)
    );
    assert_eq!(state.status_message, expected_status);

    assert_releases_are_noop(state, expected_w, expected_h);
}

#[test]
fn confirm_new_canvas_clears_all_transients_and_makes_resize_releases_noop() {
    let mut state = small_state(8, 6);
    seed_all_transients(&mut state);
    let gen0 = state.document_generation;
    let expected_fill = state.preferences.default_background_color;
    state.modal = ActiveModal::NewCanvas {
        width_text: "12".to_owned(),
        height_text: "9".to_owned(),
        error: None,
    };

    state.confirm_new_canvas();

    assert!(state.active_path.is_none());
    assert_transients_cleared_and_releases_are_noop(
        &mut state,
        gen0 + 1,
        12,
        9,
        expected_fill,
        "Created 12x9 canvas",
    );
}

#[test]
fn confirm_open_path_clears_all_transients_and_makes_resize_releases_noop() {
    let path = unique_temp_path("replace-doc-open.png");
    let png = Canvas::new(10, 7, Color::BLUE)
        .unwrap()
        .to_png_bytes()
        .unwrap();
    fs::write(&path, &png).unwrap();

    let mut state = small_state(8, 6);
    seed_all_transients(&mut state);
    let gen0 = state.document_generation;
    state.modal = ActiveModal::OpenPath {
        path_text: path.display().to_string(),
        error: None,
    };

    state.confirm_open_path();
    let _ = fs::remove_file(&path);

    assert_eq!(state.active_path, Some(path.clone()));
    assert_transients_cleared_and_releases_are_noop(
        &mut state,
        gen0 + 1,
        10,
        7,
        Color::BLUE,
        &format!("Opened {} (10x7)", path.display()),
    );
}

#[test]
fn open_png_bytes_clears_all_transients_and_makes_resize_releases_noop() {
    let png = Canvas::new(6, 5, Color::GREEN)
        .unwrap()
        .to_png_bytes()
        .unwrap();

    let mut state = small_state(8, 6);
    seed_all_transients(&mut state);
    let gen0 = state.document_generation;

    state.open_png_bytes("/virtual/art.png", &png).unwrap();

    assert_eq!(state.active_path, Some("art.png".into()));
    assert_transients_cleared_and_releases_are_noop(
        &mut state,
        gen0 + 1,
        6,
        5,
        Color::GREEN,
        "Opened art.png (6x5)",
    );
}
