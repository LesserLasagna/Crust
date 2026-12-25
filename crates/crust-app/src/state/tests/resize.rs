use crust_core::{Canvas, Color, MAX_PNG_DIMENSION, Point, ResizeMode, SelectionRect, Tool};

use super::small_state;
use crate::state::{ActiveModal, ActiveSelection, PointerButton, ResizeHandle, ShortcutCommand};

fn patterned_2x2() -> super::PaintAppState {
    let mut canvas = Canvas::new(2, 2, Color::WHITE).unwrap();
    assert!(canvas.set_pixel(0, 0, Color::RED));
    assert!(canvas.set_pixel(1, 0, Color::GREEN));
    assert!(canvas.set_pixel(0, 1, Color::BLUE));
    assert!(canvas.set_pixel(1, 1, Color::BLACK));
    canvas.mark_clean();
    super::PaintAppState::with_canvas(canvas)
}

#[test]
fn right_and_bottom_handles_preview_and_clamp_independently() {
    let mut state = small_state(10, 8);
    state.texture_dirty = false;

    state.begin_canvas_resize(ResizeHandle::Right);
    assert!(state.status_bar_summary().contains("10x8 → 10x8"));
    state.update_canvas_resize(14.6, 99.0);
    let drag = state.resize_drag.unwrap();
    assert_eq!((drag.preview_width, drag.preview_height), (15, 8));
    assert!(state.status_bar_summary().contains("10x8 → 15x8"));
    assert_eq!((state.canvas.width(), state.canvas.height()), (10, 8));
    assert!(!state.canvas.is_dirty() && !state.history.can_undo() && !state.texture_dirty);

    // Non-finite preserves axis; out-of-range clamps to [1, MAX_PNG_DIMENSION]
    state.update_canvas_resize(f32::NAN, 12.0);
    assert_eq!(state.resize_drag.unwrap().preview_width, 15);
    state.update_canvas_resize(-5.0, 12.0);
    assert_eq!(state.resize_drag.unwrap().preview_width, 1);
    state.update_canvas_resize(99_999.0, 12.0);
    assert_eq!(state.resize_drag.unwrap().preview_width, MAX_PNG_DIMENSION);
    state.cancel_canvas_resize();
    assert!(state.resize_drag.is_none());
    assert!(state.status_bar_summary().contains(" · 10x8 · "));
}

#[test]
fn bottom_and_corner_handles_preview_without_mutating() {
    let mut state = small_state(10, 8);

    state.begin_canvas_resize(ResizeHandle::Bottom);
    state.update_canvas_resize(50.0, 0.2);
    assert_eq!(
        (
            state.resize_drag.unwrap().preview_width,
            state.resize_drag.unwrap().preview_height
        ),
        (10, 1)
    );
    state.update_canvas_resize(50.0, 11.6);
    assert_eq!(state.resize_drag.unwrap().preview_height, 12);
    state.update_canvas_resize(50.0, f32::NEG_INFINITY);
    assert_eq!(state.resize_drag.unwrap().preview_height, 12);
    state.cancel_canvas_resize();

    state.begin_canvas_resize(ResizeHandle::BottomRight);
    state.update_canvas_resize(19.4, 20.6);
    assert!(state.status_bar_summary().contains("10x8 → 19x21"));
    assert_eq!((state.canvas.width(), state.canvas.height()), (10, 8));
    assert!(!state.canvas.is_dirty());
}

#[test]
fn begin_canvas_resize_is_inert_behind_modal() {
    let mut state = small_state(10, 8);
    state.open_resize_modal();
    state.begin_canvas_resize(ResizeHandle::BottomRight);
    assert!(state.resize_drag.is_none());
}

#[test]
fn commit_canvas_resize_ignores_noop_release() {
    let mut state = small_state(4, 3);
    state.canvas.mark_clean();
    state.texture_dirty = false;
    state.selection = Some(ActiveSelection {
        bounds: SelectionRect {
            x: 0,
            y: 0,
            width: 2,
            height: 2,
        },
        floating: None,
    });

    state.begin_canvas_resize(ResizeHandle::BottomRight);
    state.update_canvas_resize(4.2, 2.8);
    state.commit_canvas_resize();
    assert!(state.resize_drag.is_none());
    assert!(!state.canvas.is_dirty() && !state.history.can_undo() && !state.texture_dirty);
    assert!(state.selection.is_some());
}

#[test]
fn commit_canvas_resize_applies_crop_with_single_undo() {
    let mut state = small_state(4, 3);
    state.set_secondary_color(Color::BLUE);
    assert!(state.canvas.set_pixel(0, 0, Color::RED));
    state.canvas.mark_clean();
    state.texture_dirty = false;

    state.begin_canvas_resize(ResizeHandle::BottomRight);
    state.update_canvas_resize(6.0, 5.0);
    state.commit_canvas_resize();
    assert!(state.resize_drag.is_none() && state.texture_dirty && state.canvas.is_dirty());
    assert_eq!((state.canvas.width(), state.canvas.height()), (6, 5));
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 4), Some(Color::BLUE));
    assert_eq!(state.status_message, "Resized canvas to 6x5");
    assert_eq!(state.history.undo_len(), 1);

    assert!(state.undo());
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 3));
    assert!(!state.history.can_undo());
    assert!(state.redo());
    assert_eq!((state.canvas.width(), state.canvas.height()), (6, 5));
    assert_eq!(state.canvas.get_pixel(5, 4), Some(Color::BLUE));
}

#[test]
fn escape_cancels_active_resize_drag_without_disturbing_selection() {
    let mut state = small_state(8, 8);
    let sel = ActiveSelection {
        bounds: SelectionRect {
            x: 1,
            y: 1,
            width: 3,
            height: 3,
        },
        floating: None,
    };
    state.selection = Some(sel.clone());
    state.begin_canvas_resize(ResizeHandle::Right);
    state.update_canvas_resize(16.0, 8.0);

    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert!(state.resize_drag.is_none());
    assert_eq!(state.selection, Some(sel));
    assert_eq!((state.canvas.width(), state.canvas.height()), (8, 8));
    assert!(!state.canvas.is_dirty() && !state.history.can_undo());
}

#[test]
fn resize_modal_validates_bounds_and_ignores_same_size_stretch() {
    let mut state = patterned_2x2();

    // Same-size confirm is a no-op even when mode == Stretch
    state.open_resize_modal();
    if let ActiveModal::ResizeCanvas { mode, .. } = &mut state.modal {
        *mode = ResizeMode::Stretch;
    }
    state.confirm_resize_canvas();
    assert_eq!(state.modal, ActiveModal::None);
    assert!(!state.canvas.is_dirty() && !state.history.can_undo());

    // Dimensions above MAX_PNG_DIMENSION and non-integers rejected inline
    state.open_resize_modal();
    for bad in [(MAX_PNG_DIMENSION + 1).to_string(), "abc".to_owned()] {
        if let ActiveModal::ResizeCanvas { width_text, .. } = &mut state.modal {
            *width_text = bad;
        }
        state.confirm_resize_canvas();
        assert!(matches!(
            state.modal,
            ActiveModal::ResizeCanvas { error: Some(_), .. }
        ));
        assert_eq!(state.canvas.width(), 2);
    }
}

#[test]
fn resize_modal_crop_and_stretch_undoable() {
    let mut state = patterned_2x2();
    state.set_secondary_color(Color::GREEN);

    state.open_resize_modal();
    if let ActiveModal::ResizeCanvas {
        width_text,
        height_text,
        mode,
        ..
    } = &mut state.modal
    {
        *width_text = "4".to_owned();
        *height_text = "4".to_owned();
        *mode = ResizeMode::Stretch;
    }
    state.confirm_resize_canvas();
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 4));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(3, 3), Some(Color::BLACK));
    assert_eq!(state.history.undo_len(), 1);
    assert!(state.undo());
    assert_eq!((state.canvas.width(), state.canvas.height()), (2, 2));

    state.open_resize_modal();
    if let ActiveModal::ResizeCanvas {
        width_text,
        height_text,
        mode,
        ..
    } = &mut state.modal
    {
        *width_text = "4".to_owned();
        *height_text = "3".to_owned();
        *mode = ResizeMode::Crop;
    }
    state.confirm_resize_canvas();
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 3));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::BLACK));
    assert_eq!(state.canvas.get_pixel(3, 2), Some(Color::GREEN));
}

#[test]
fn resize_modal_aspect_ratio_lock_syncs_both_directions() {
    let mut state = small_state(200, 100);
    state.open_resize_modal();

    // Unlocked by default: editing width leaves height unchanged
    if let ActiveModal::ResizeCanvas {
        lock_aspect,
        aspect_ratio,
        width_text,
        ..
    } = &mut state.modal
    {
        assert!(!*lock_aspect);
        assert!((*aspect_ratio - 2.0).abs() < 1e-9);
        *width_text = "400".to_owned();
    }
    state.sync_resize_width();
    if let ActiveModal::ResizeCanvas { height_text, .. } = &state.modal {
        assert_eq!(height_text, "100");
    }

    // Turning lock on refreshes ratio from current valid parsed dims (400x100 => 4.0)
    state.set_resize_lock_aspect(true);
    if let ActiveModal::ResizeCanvas {
        width_text,
        aspect_ratio,
        ..
    } = &mut state.modal
    {
        assert!((*aspect_ratio - 4.0).abs() < 1e-9);
        *width_text = "200".to_owned();
    }
    state.sync_resize_width();
    if let ActiveModal::ResizeCanvas { height_text, .. } = &state.modal {
        assert_eq!(height_text, "50");
    }

    // Editing height updates width proportionally
    if let ActiveModal::ResizeCanvas { height_text, .. } = &mut state.modal {
        *height_text = "25".to_owned();
    }
    state.sync_resize_height();
    if let ActiveModal::ResizeCanvas { width_text, .. } = &state.modal {
        assert_eq!(width_text, "100");
    }

    // Clamps to MAX_PNG_DIMENSION when scaled value exceeds limit
    if let ActiveModal::ResizeCanvas { height_text, .. } = &mut state.modal {
        *height_text = "10000".to_owned();
    }
    state.sync_resize_height();
    if let ActiveModal::ResizeCanvas { width_text, .. } = &state.modal {
        assert_eq!(*width_text, MAX_PNG_DIMENSION.to_string());
    }

    // Invalid/empty edited field leaves paired field untouched
    if let ActiveModal::ResizeCanvas { width_text, .. } = &mut state.modal {
        width_text.clear();
    }
    state.sync_resize_width();
    if let ActiveModal::ResizeCanvas { height_text, .. } = &state.modal {
        assert_eq!(height_text, "10000");
    }

    // Unlock stops syncing
    state.set_resize_lock_aspect(false);
    if let ActiveModal::ResizeCanvas { width_text, .. } = &mut state.modal {
        *width_text = "50".to_owned();
    }
    state.sync_resize_width();
    if let ActiveModal::ResizeCanvas { height_text, .. } = &state.modal {
        assert_eq!(height_text, "10000");
    }
}

#[test]
fn resize_commits_pending_text_and_clears_selection() {
    let mut state = small_state(16, 16);
    state.set_tool(Tool::Text);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.set_text_entry_text("A");
    assert!(state.text_entry.is_some());

    state.begin_canvas_resize(ResizeHandle::Right);
    state.update_canvas_resize(20.0, 16.0);
    state.commit_canvas_resize();
    assert!(state.text_entry.is_none());
    assert_eq!(state.canvas.width(), 20);
    assert_eq!(state.canvas.height(), 16);
}

#[test]
fn rejected_over_budget_resize_preserves_pending_text_selection_and_history() {
    // 1. Handle drag commit with pending text entry and selection.
    let mut state = small_state(16, 16);
    state.set_tool(Tool::Text);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.set_text_entry_text("keep");
    let bounds = SelectionRect::new(2, 2, 4, 4).unwrap();
    state.selection = Some(ActiveSelection {
        bounds,
        floating: None,
    });
    let before_rgba = state.canvas.as_rgba().to_vec();
    let before_dirty = state.canvas.is_dirty();
    let before_undo = state.history.undo_len();

    state.resize_drag = Some(crate::state::CanvasResizeDrag {
        handle: ResizeHandle::BottomRight,
        preview_width: 4097,
        preview_height: 4096,
    });
    state.commit_canvas_resize();
    assert!(state.text_entry.is_some());
    assert_eq!(state.selection.as_ref().map(|s| s.bounds), Some(bounds));
    assert_eq!((state.canvas.width(), state.canvas.height()), (16, 16));
    assert_eq!(state.canvas.as_rgba(), before_rgba.as_slice());
    assert_eq!(state.canvas.is_dirty(), before_dirty);
    assert_eq!(state.history.undo_len(), before_undo);
    assert!(state.status_message.contains("Resize failed"));

    // 2. Modal confirm with both Crop and Stretch modes.
    for mode in [ResizeMode::Crop, ResizeMode::Stretch] {
        state.modal = ActiveModal::ResizeCanvas {
            width_text: "4097".to_owned(),
            height_text: "4096".to_owned(),
            mode,
            lock_aspect: false,
            aspect_ratio: 1.0,
            error: None,
        };
        state.confirm_resize_canvas();
        assert!(state.text_entry.is_some());
        assert_eq!(state.selection.as_ref().map(|s| s.bounds), Some(bounds));
        assert_eq!((state.canvas.width(), state.canvas.height()), (16, 16));
        assert_eq!(state.canvas.as_rgba(), before_rgba.as_slice());
        assert_eq!(state.canvas.is_dirty(), before_dirty);
        assert_eq!(state.history.undo_len(), before_undo);
        assert!(matches!(
            &state.modal,
            ActiveModal::ResizeCanvas { error: Some(msg), .. } if msg.contains("4097x4096")
        ));
    }
}
