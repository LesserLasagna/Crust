use crust_core::{Color, Point, SelectionBuffer, SelectionRect, Tool};

use super::{PointerButton, small_state};
use crate::state::SelectionResizeHandle;

#[test]
fn drag_inside_active_selection_lifts_and_moves_without_new_marquee() {
    let mut state = small_state(10, 10);
    assert!(state.canvas.set_pixel(2, 2, Color::RED));
    state.set_tool(Tool::Select);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.continue_stroke(Point::new(3, 3));
    state.end_stroke();
    assert_eq!(state.selection_outline_rect(), Some((1, 1, 3, 3)));

    // Drag inside (2, 2) -> moves floating selection by (+3, +2) without starting a marquee.
    state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    state.continue_stroke(Point::new(5, 4));
    state.end_stroke();

    assert_eq!(state.selection_outline_rect(), Some((4, 3, 3, 3)));
    state.commit_floating_selection();
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::WHITE));
    assert_eq!(state.canvas.get_pixel(5, 4), Some(Color::RED));
}

#[test]
fn selection_resize_handles_scale_with_pinned_opposite_anchor_and_shift_aspect_lock() {
    let mut state = small_state(16, 16);
    assert!(state.canvas.set_pixel(2, 2, Color::RED));
    assert!(state.canvas.set_pixel(5, 3, Color::BLUE));
    state.set_tool(Tool::Select);
    // Select 4x2 region at (2, 2) .. (5, 3)
    state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    state.continue_stroke(Point::new(5, 3));
    state.end_stroke();
    assert_eq!(state.selection_outline_rect(), Some((2, 2, 4, 2)));

    // 1. Drag SouthEast handle with Shift held: 4x2 (2:1) dragged to width 8 -> height locks to 4.
    state.begin_selection_resize(SelectionResizeHandle::SouthEast);
    state.update_selection_resize(10.0, 5.0, true);
    assert_eq!(state.selection_outline_rect(), Some((2, 2, 8, 4)));
    assert!(!state.history.can_undo());

    // Releasing keeps selection floating at 8x4.
    state.commit_selection_resize();
    assert_eq!(state.selection_outline_rect(), Some((2, 2, 8, 4)));
    assert!(!state.history.can_undo());

    // Escape restores original 16x16 canvas with zero history entry.
    state.cancel_selection_or_drag();
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 3), Some(Color::BLUE));
    assert!(!state.history.can_undo());

    // 2. Drag NorthWest handle without Shift: opposite bottom-right corner (6, 4) stays pinned.
    state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    state.continue_stroke(Point::new(5, 3));
    state.end_stroke();
    state.begin_selection_resize(SelectionResizeHandle::NorthWest);
    state.update_selection_resize(1.0, 1.0, false);
    // Right edge was 2 + 4 = 6 -> new_w = 5, new_x = 1; bottom edge was 2 + 2 = 4 -> new_h = 3, new_y = 1.
    assert_eq!(state.selection_outline_rect(), Some((1, 1, 5, 3)));
    state.commit_selection_resize();

    // Commit pushes single undo step and writes scaled pixels.
    state.commit_floating_selection();
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 3), Some(Color::BLUE));

    // Single Undo restores original pixels.
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 3), Some(Color::BLUE));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::WHITE));
}

#[test]
fn pasting_rgba_with_transparency_uses_alpha_compositing_in_preview_and_commit() {
    let mut state = small_state(6, 6);
    assert!(state.canvas.set_pixel(0, 0, Color::RED));
    assert!(state.canvas.set_pixel(1, 0, Color::BLACK));

    // 2x1 patch: (0,0) transparent, (1,0) semi-transparent blue (alpha=128).
    let mut rgba = Vec::with_capacity(8);
    rgba.extend_from_slice(&[0, 0, 0, 0]);
    rgba.extend_from_slice(&[0, 0, 255, 128]);
    let patch = SelectionBuffer::from_rgba(2, 1, rgba).unwrap();

    state.place_pasted_patch(patch, None).unwrap();
    let sel = state.selection.as_ref().unwrap();
    let floating = sel.floating.as_ref().unwrap();
    assert!(floating.composite_alpha);

    // Live preview preserves RED under transparent pixel and blends semi-transparent BLUE over BLACK.
    let preview = state.display_rgba();
    assert_eq!(&preview[0..4], &[255, 0, 0, 255]);
    assert_eq!(preview[7], 255);
    assert!(preview[6] > 100 && preview[6] < 200);

    // Commit preserves RED and blends BLUE.
    state.commit_floating_selection();
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));
    let committed = state.canvas.get_pixel(1, 0).unwrap();
    assert_eq!(committed.a, 255);
    assert!(committed.b > 100 && committed.b < 200);

    let _ = SelectionRect::new(0, 0, 2, 1);
}
