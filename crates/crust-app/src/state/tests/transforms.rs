use crust_core::{Canvas, Color, ImageTransform, Point, SelectionRect, Tool};

use super::{select_rect, small_state};
use crate::state::PointerButton;

#[test]
fn whole_canvas_rotation_undo_redo_and_cancel_drag() {
    let mut state = small_state(4, 2);
    assert!(state.canvas.set_pixel(0, 0, Color::RED));
    assert!(state.canvas.set_pixel(3, 1, Color::BLUE));
    state.canvas.mark_clean();
    state.texture_dirty = false;

    // Active shape preview is discarded without leaking into the transform snapshot
    state.set_tool(Tool::Rect);
    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.continue_stroke(Point::new(2, 1));
    assert!(state.drag.is_some());

    state.apply_transform(ImageTransform::Rotate90Cw);
    assert!(state.drag.is_none());
    assert!(state.texture_dirty);
    assert!(state.canvas.is_dirty());
    assert_eq!((state.canvas.width(), state.canvas.height()), (2, 4));
    assert_eq!(state.canvas.get_pixel(1, 0), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(0, 3), Some(Color::BLUE));
    assert_eq!(state.status_message, "Rotated 90° CW (2x4)");

    // Undo restores both pre-transform dimensions and pixels
    assert!(state.undo());
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 2));
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(3, 1), Some(Color::BLUE));

    // Redo reapplies rotated dimensions and pixels
    assert!(state.redo());
    assert_eq!((state.canvas.width(), state.canvas.height()), (2, 4));
    assert_eq!(state.canvas.get_pixel(1, 0), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(0, 3), Some(Color::BLUE));
}

#[test]
fn whole_canvas_flips_invert_and_ccw_update_status_and_undo() {
    let mut state = small_state(2, 4);
    assert!(state.canvas.set_pixel(1, 0, Color::RED));

    state.apply_transform(ImageTransform::InvertColors);
    assert_eq!(state.status_message, "Inverted colors");
    assert_eq!(
        state.canvas.get_pixel(1, 0),
        Some(Color::rgba(0, 255, 255, 255))
    );
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(1, 0), Some(Color::RED));

    state.apply_transform(ImageTransform::FlipHorizontal);
    assert_eq!(state.status_message, "Flipped horizontally");
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));

    state.apply_transform(ImageTransform::FlipVertical);
    assert_eq!(state.status_message, "Flipped vertically");
    assert_eq!(state.canvas.get_pixel(0, 3), Some(Color::RED));

    state.apply_transform(ImageTransform::Rotate180);
    assert_eq!(state.status_message, "Rotated 180°");
    assert_eq!(state.canvas.get_pixel(1, 0), Some(Color::RED));

    state.apply_transform(ImageTransform::Rotate90Ccw);
    assert_eq!(state.status_message, "Rotated 90° CCW (4x2)");
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 2));
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));
}

#[test]
fn active_selection_transforms_lift_update_bounds_and_escape_restores() {
    let mut state = small_state(10, 10);
    assert!(state.canvas.set_pixel(2, 2, Color::RED));
    assert!(state.canvas.set_pixel(5, 3, Color::GREEN));
    state.canvas.mark_clean();
    state.set_secondary_color(Color::YELLOW);

    // Select 4x2 region [2..6, 2..4]
    select_rect(&mut state, Point::new(2, 2), Point::new(5, 3));
    assert!(state.selection.as_ref().unwrap().floating.is_none());

    // First transform lifts stationary selection, clears origin with secondary_color, and swaps bounds
    state.apply_transform(ImageTransform::Rotate90Cw);
    assert_eq!((state.canvas.width(), state.canvas.height()), (10, 10));
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::YELLOW));
    assert_eq!(state.canvas.get_pixel(5, 3), Some(Color::YELLOW));
    assert_eq!(state.status_message, "Rotated 90° CW (selection)");
    assert_eq!(state.selection_outline_rect(), Some((2, 2, 2, 4)));
    assert_eq!(
        state.selection.as_ref().unwrap().bounds,
        SelectionRect::new(2, 2, 2, 4).unwrap()
    );

    let preview = Canvas::from_rgba(10, 10, state.display_rgba().to_vec()).unwrap();
    assert_eq!(preview.get_pixel(3, 2), Some(Color::RED));
    assert_eq!(preview.get_pixel(2, 5), Some(Color::GREEN));

    // Second transform on already-floating selection mutates floating patch without losing origin_snapshot
    state.apply_transform(ImageTransform::FlipVertical);
    assert_eq!(state.status_message, "Flipped vertically (selection)");
    let flipped_preview = Canvas::from_rgba(10, 10, state.display_rgba().to_vec()).unwrap();
    assert_eq!(flipped_preview.get_pixel(3, 5), Some(Color::RED));
    assert_eq!(flipped_preview.get_pixel(2, 2), Some(Color::GREEN));

    // Escape cancels floating transform and restores clean pre-lift canvas
    state.cancel_selection_or_drag();
    assert!(state.selection.is_none());
    assert!(!state.canvas.is_dirty());
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 3), Some(Color::GREEN));
}

#[test]
fn active_selection_transform_commit_supports_single_step_undo_redo() {
    let mut state = small_state(10, 10);
    assert!(state.canvas.set_pixel(2, 2, Color::RED));
    assert!(state.canvas.set_pixel(5, 3, Color::GREEN));

    select_rect(&mut state, Point::new(2, 2), Point::new(5, 3));
    state.apply_transform(ImageTransform::InvertColors);
    state.commit_floating_selection();
    assert!(state.selection.is_none());
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(
        state.canvas.get_pixel(2, 2),
        Some(Color::rgba(0, 255, 255, 255))
    );
    assert_eq!(
        state.canvas.get_pixel(5, 3),
        Some(Color::rgba(255, 0, 255, 255))
    );

    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 3), Some(Color::GREEN));
    assert!(state.redo());
    assert_eq!(
        state.canvas.get_pixel(2, 2),
        Some(Color::rgba(0, 255, 255, 255))
    );
}
