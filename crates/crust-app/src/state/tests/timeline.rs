use crust_core::{Color, ImageTransform, Point, Tool};

use super::{drag_move, select_rect, small_state};
use crate::preferences::UserPreferences;
use crate::state::{PaintAppState, PointerButton};

fn stroke(state: &mut PaintAppState, tool: Tool, from: Point, to: Point) {
    state.set_tool(tool);
    state.begin_stroke(from, PointerButton::Primary);
    state.continue_stroke(to);
    state.end_stroke();
}

fn titles(state: &PaintAppState) -> Vec<&'static str> {
    (0..state.history.state_count())
        .map(|index| state.history_state_title(index))
        .collect()
}

#[test]
fn timeline_names_each_state_after_the_action_that_produced_it() {
    let mut state = small_state(12, 12);
    assert_eq!(titles(&state), ["Start"]);

    stroke(&mut state, Tool::Pencil, Point::new(1, 1), Point::new(3, 1));
    stroke(&mut state, Tool::Rect, Point::new(5, 5), Point::new(8, 8));
    stroke(&mut state, Tool::Fill, Point::new(0, 11), Point::new(0, 11));
    state.apply_transform(ImageTransform::InvertColors);
    state.clear_canvas();
    assert_eq!(
        titles(&state),
        [
            "Start",
            "Pencil",
            "Rect",
            "Fill",
            "Inverted colors",
            "Clear Canvas"
        ]
    );

    // Deleting a stationary selection is named too.
    state.set_tool(Tool::Select);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.continue_stroke(Point::new(4, 4));
    state.end_stroke();
    state.delete_selection();
    assert_eq!(titles(&state).last(), Some(&"Delete Selection"));
    assert!(state.undo());

    // Undo keeps the names of redoable states; the cursor moves instead.
    assert!(state.undo());
    assert!(state.undo());
    assert_eq!(state.history.cursor(), 3);
    assert_eq!(titles(&state).len(), 7);
    assert_eq!(state.history_state_title(5), "Clear Canvas");
}

#[test]
fn timeline_window_keeps_the_states_nearest_the_cursor() {
    let mut state = small_state(4, 4);
    assert_eq!(state.history_timeline_window(5), 0..1);
    for step in 0..9 {
        stroke(
            &mut state,
            Tool::Pencil,
            Point::new(step % 4, 0),
            Point::new(step % 4, 0),
        );
    }
    // Ten states, cursor on the last one.
    assert_eq!(state.history_timeline_window(12), 0..10);
    assert_eq!(state.history_timeline_window(5), 5..10);
    assert!(state.jump_to_history_state(5));
    assert_eq!(state.history_timeline_window(5), 3..8);
    assert!(state.jump_to_history_state(0));
    assert_eq!(state.history_timeline_window(5), 0..5);
}

#[test]
fn jumping_matches_repeated_undo_and_redo_and_is_ignored_behind_a_modal() {
    let mut state = small_state(8, 8);
    for x in 0..4 {
        stroke(&mut state, Tool::Pencil, Point::new(x, 0), Point::new(x, 0));
    }
    let mut stepped = small_state(8, 8);
    for x in 0..4 {
        stroke(
            &mut stepped,
            Tool::Pencil,
            Point::new(x, 0),
            Point::new(x, 0),
        );
    }

    assert!(state.jump_to_history_state(1));
    for _ in 0..3 {
        assert!(stepped.undo());
    }
    assert_eq!(state.canvas.as_rgba(), stepped.canvas.as_rgba());
    assert_eq!(
        (state.history.undo_len(), state.history.redo_len()),
        (stepped.history.undo_len(), stepped.history.redo_len())
    );
    assert_eq!(state.status_message, "Jumped to history state: Pencil");
    assert!(state.texture_dirty);

    assert!(state.jump_to_history_state(3));
    assert!(stepped.redo());
    assert!(stepped.redo());
    assert_eq!(state.canvas.as_rgba(), stepped.canvas.as_rgba());
    assert_eq!(state.history.cursor(), 3);

    // The current state, out-of-range indices, and open modals change nothing.
    assert!(!state.jump_to_history_state(3));
    assert!(!state.jump_to_history_state(5));
    state.open_omni_bar();
    assert!(!state.jump_to_history_state(0));
    assert_eq!(state.history.cursor(), 3);
}

#[test]
fn jumping_discards_text_drafts_and_shape_previews_like_undo() {
    let mut state = small_state(8, 8);
    stroke(&mut state, Tool::Pencil, Point::new(0, 0), Point::new(0, 0));
    stroke(&mut state, Tool::Pencil, Point::new(1, 0), Point::new(1, 0));
    state.set_tool(Tool::Text);
    state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    assert!(state.text_entry.is_some());

    assert!(state.jump_to_history_state(0));
    assert!(state.text_entry.is_none());
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::WHITE));

    state.set_tool(Tool::Line);
    state.begin_stroke(Point::new(0, 5), PointerButton::Primary);
    state.continue_stroke(Point::new(5, 5));
    assert!(state.jump_to_history_state(2));
    state.end_stroke();
    assert_eq!(state.canvas.get_pixel(3, 5), Some(Color::WHITE));
    assert_eq!(state.history.cursor(), 2);
}

#[test]
fn history_moves_highlight_the_changed_region_and_fade_out() {
    let mut state = small_state(10, 10);
    stroke(&mut state, Tool::Pencil, Point::new(2, 3), Point::new(5, 3));
    stroke(&mut state, Tool::Pencil, Point::new(7, 7), Point::new(7, 8));
    assert_eq!(state.history_flash_at(0.0), None);

    assert!(state.undo());
    let (bounds, opacity) = state.history_flash_at(10.0).unwrap();
    assert_eq!(bounds, (7, 7, 1, 2));
    assert!((opacity - 1.0).abs() < f32::EPSILON);
    let (_, later) = state.history_flash_at(10.2).unwrap();
    assert!(later > 0.0 && later < 1.0);
    assert_eq!(state.history_flash_at(10.5), None);
    assert_eq!(state.history_flash, None);

    assert!(state.redo());
    assert_eq!(state.history_flash_at(1.0).map(|f| f.0), Some((7, 7, 1, 2)));

    // A jump highlights everything that differs between its two end states.
    assert!(state.jump_to_history_state(0));
    assert_eq!(state.history_flash_at(2.0).map(|f| f.0), Some((2, 3, 6, 6)));

    // A new edit invalidates a highlight that is still fading.
    stroke(&mut state, Tool::Pencil, Point::new(0, 0), Point::new(0, 0));
    assert_eq!(state.history_flash_at(2.1), None);

    // A dimension change highlights the whole restored canvas.
    state.apply_transform(ImageTransform::Rotate90Cw);
    state.canvas.resize(4, 6, Color::WHITE).unwrap();
    assert!(state.undo());
    assert_eq!(
        state.history_flash_at(3.0).map(|f| f.0),
        Some((0, 0, 10, 10))
    );
}

#[test]
fn history_moves_without_pixel_changes_or_with_effects_disabled_do_not_highlight() {
    let mut state = small_state(6, 6);
    // Painting white on white records an edit that changes no pixel.
    state.set_primary_color(Color::WHITE);
    stroke(&mut state, Tool::Pencil, Point::new(1, 1), Point::new(1, 1));
    assert!(state.undo());
    assert_eq!(state.history_flash, None);

    let mut quiet = PaintAppState::with_canvas(small_state(6, 6).canvas);
    quiet.apply_preferences(UserPreferences {
        history_transition_effects: false,
        ..UserPreferences::default()
    });
    stroke(&mut quiet, Tool::Pencil, Point::new(1, 1), Point::new(1, 1));
    stroke(&mut quiet, Tool::Pencil, Point::new(2, 2), Point::new(2, 2));
    assert!(quiet.undo());
    assert!(quiet.redo());
    assert!(quiet.jump_to_history_state(0));
    assert_eq!(quiet.history_flash, None);
    assert_eq!(quiet.history_flash_at(0.0), None);
}

#[test]
fn timeline_visibility_follows_the_toggle_and_the_settings_preference() {
    let mut state = small_state(4, 4);
    assert!(state.show_history_timeline);
    state.toggle_history_timeline();
    assert!(!state.show_history_timeline);
    assert_eq!(state.status_message, "History timeline hidden");
    state.toggle_history_timeline();
    assert_eq!(state.status_message, "History timeline shown");

    state.open_settings_modal();
    if let crate::state::ActiveModal::Settings(draft) = &mut state.modal {
        assert!(draft.show_history_timeline && draft.history_transition_effects);
        draft.show_history_timeline = false;
        draft.history_transition_effects = false;
    }
    state.confirm_settings();
    assert!(!state.show_history_timeline);
    assert!(!state.preferences.show_history_timeline);
    assert!(!state.preferences.history_transition_effects);
}

#[test]
fn backward_jump_keeps_its_target_when_committing_a_floating_move_evicts_states() {
    let build = || {
        let mut state = small_state(8, 8);
        state.history.set_max_snapshots(2);
        stroke(&mut state, Tool::Pencil, Point::new(0, 0), Point::new(0, 0));
        let second = state.canvas.clone();
        stroke(&mut state, Tool::Pencil, Point::new(1, 0), Point::new(1, 0));
        select_rect(&mut state, Point::new(0, 0), Point::new(1, 1));
        drag_move(&mut state, Point::new(0, 0), Point::new(4, 4));
        assert!(
            state
                .selection
                .as_ref()
                .is_some_and(|s| s.floating.is_some())
        );
        (state, second)
    };

    // Committing the move evicts the oldest state; the clicked state is still reached.
    let (mut state, second) = build();
    assert!(state.jump_to_history_state(1));
    assert_eq!(state.canvas.as_rgba(), second.as_rgba());

    // The oldest state itself is evicted by the commit: the jump is abandoned.
    let (mut state, _) = build();
    assert!(!state.jump_to_history_state(0));
    assert_eq!(state.status_message, "History state is no longer available");
    assert_eq!(
        state.history_state_title(state.history.cursor()),
        "Move Selection"
    );
}

#[test]
fn floating_commits_are_named_after_the_action_that_created_them() {
    let mut state = small_state(8, 8);
    stroke(&mut state, Tool::Pencil, Point::new(0, 0), Point::new(1, 1));
    select_rect(&mut state, Point::new(0, 0), Point::new(2, 2));
    state.apply_transform(ImageTransform::InvertColors);
    state.commit_floating_selection();
    assert_eq!(titles(&state).last(), Some(&"Inverted colors"));

    select_rect(&mut state, Point::new(0, 0), Point::new(2, 2));
    state.copy_selection();
    state.paste_selection();
    state.apply_transform(ImageTransform::FlipHorizontal);
    state.commit_floating_selection();
    assert_eq!(titles(&state).last(), Some(&"Paste"));
}

#[test]
fn undoing_a_resize_that_history_cannot_keep_for_redo_still_highlights_the_canvas() {
    let mut state = small_state(4, 4);
    stroke(&mut state, Tool::Pencil, Point::new(0, 0), Point::new(0, 0));
    // The live canvas grows without a redo snapshot being retainable.
    state.history = {
        let mut history = crust_core::History::with_byte_budget(8, 4 * 4 * 4);
        history.push_labeled(&small_state(4, 4).canvas, "Resize Canvas");
        history
    };
    state.canvas.resize(8, 8, Color::WHITE).unwrap();
    assert!(state.undo());
    assert!(!state.history.can_redo());
    assert_eq!(state.history_flash_at(0.0).map(|f| f.0), Some((0, 0, 4, 4)));
}

#[test]
fn cut_is_named_in_the_timeline_and_committed_pixels_exclude_a_floating_move() {
    let mut state = small_state(8, 8);
    stroke(&mut state, Tool::Pencil, Point::new(0, 0), Point::new(1, 1));
    select_rect(&mut state, Point::new(0, 0), Point::new(2, 2));
    state.cut_selection();
    assert_eq!(titles(&state).last(), Some(&"Cut"));

    stroke(&mut state, Tool::Pencil, Point::new(0, 0), Point::new(1, 1));
    let committed = state.canvas.clone();
    assert_eq!(state.committed_canvas().as_rgba(), committed.as_rgba());
    select_rect(&mut state, Point::new(0, 0), Point::new(2, 2));
    drag_move(&mut state, Point::new(0, 0), Point::new(4, 4));
    // The lifted region is cut out of the live canvas, not out of the committed pixels.
    assert_ne!(state.canvas.as_rgba(), committed.as_rgba());
    assert_eq!(state.committed_canvas().as_rgba(), committed.as_rgba());
}

#[test]
fn interrupted_jump_reports_where_it_stopped_and_a_resize_jump_highlights_the_canvas() {
    // Byte budget of four 4x1 snapshots; the wider live canvas evicts the oldest on undo.
    let mut state = small_state(4, 1);
    state.history = crust_core::History::with_byte_budget(8, 64);
    for x in 0..3 {
        stroke(&mut state, Tool::Pencil, Point::new(x, 0), Point::new(x, 0));
    }
    state
        .history
        .push_labeled(&state.canvas.clone(), "Resize Canvas");
    state.canvas.resize(8, 1, Color::WHITE).unwrap();
    assert_eq!(state.history.cursor(), 4);

    assert!(!state.jump_to_history_state(0));
    assert!(
        state
            .status_message
            .starts_with("History state is no longer available; stopped at: ")
    );
    // The canvas shrank back, so the whole restored canvas is highlighted.
    assert_eq!(state.canvas.width(), 4);
    assert_eq!(state.history_flash_at(0.0).map(|f| f.0), Some((0, 0, 4, 1)));
}

/// Builds Start 1x1, 6x1 (optionally painted), 1x1, then a live blank 6x1 canvas
/// under a 64-byte budget, so jumping to the start evicts it on the way.
fn resized_back_and_forth(paint: bool) -> PaintAppState {
    let mut state = small_state(1, 1);
    state.history = crust_core::History::with_byte_budget(8, 64);
    state
        .history
        .push_labeled(&state.canvas.clone(), "Resize Canvas");
    state.canvas.resize(6, 1, Color::WHITE).unwrap();
    if paint {
        stroke(&mut state, Tool::Pencil, Point::new(4, 0), Point::new(4, 0));
    } else {
        // An edit that changed no pixel still adds a state.
        state.history.push_labeled(&state.canvas.clone(), "Pencil");
    }
    state
        .history
        .push_labeled(&state.canvas.clone(), "Resize Canvas");
    state.canvas.resize(1, 1, Color::WHITE).unwrap();
    state
        .history
        .push_labeled(&state.canvas.clone(), "Resize Canvas");
    state.canvas.resize(6, 1, Color::WHITE).unwrap();
    state
}

#[test]
fn interrupted_jump_that_stops_at_the_outgoing_size_highlights_only_the_difference() {
    // The 1x1 target is evicted on the way; the jump stops at the painted 6x1 state.
    let mut state = resized_back_and_forth(true);
    assert_eq!(state.history.jump_outgoing_index(&state.canvas, 0), None);
    assert_eq!(state.history.cursor(), 4);
    assert!(!state.jump_to_history_state(0));
    assert_eq!(state.canvas.width(), 6);
    assert_eq!(state.canvas.get_pixel(4, 0), Some(Color::BLACK));
    assert_eq!(state.history_flash_at(0.0).map(|f| f.0), Some((4, 0, 1, 1)));

    // Stopping on pixels identical to the outgoing canvas highlights nothing.
    let mut state = resized_back_and_forth(false);
    assert_eq!(state.history.jump_outgoing_index(&state.canvas, 0), None);
    let outgoing = state.canvas.clone();
    assert!(!state.jump_to_history_state(0));
    assert!(
        state
            .status_message
            .starts_with("History state is no longer available; stopped at: ")
    );
    assert_eq!(state.canvas, outgoing);
    assert_eq!(state.history_flash_at(0.0), None);
}

#[test]
fn non_evicting_jump_diffs_without_cloning_and_highlights_expected_bounds() {
    let mut state = small_state(8, 8);
    stroke(&mut state, Tool::Pencil, Point::new(1, 2), Point::new(1, 2));
    stroke(&mut state, Tool::Pencil, Point::new(5, 6), Point::new(5, 6));
    assert_eq!(state.history.jump_outgoing_index(&state.canvas, 0), Some(2));

    assert!(state.jump_to_history_state(0));
    assert_eq!(state.history_flash_at(0.0).map(|f| f.0), Some((1, 2, 5, 5)));
    assert_eq!(state.history.jump_outgoing_index(&state.canvas, 2), Some(0));
    assert!(state.jump_to_history_state(2));
    assert_eq!(state.history_flash_at(0.0).map(|f| f.0), Some((1, 2, 5, 5)));

    // Same invariant holds across a resize when total bytes stay within budget.
    state
        .history
        .push_labeled(&state.canvas.clone(), "Resize Canvas");
    state.canvas.resize(4, 4, Color::WHITE).unwrap();
    assert_eq!(state.history.jump_outgoing_index(&state.canvas, 2), Some(3));
    assert!(state.jump_to_history_state(2));
    assert_eq!(state.history_flash_at(0.0).map(|f| f.0), Some((0, 0, 8, 8)));

    // Byte-saturated same-size history also avoids cloning backward and forward.
    let mut saturated = small_state(2, 2);
    saturated.history = crust_core::History::with_byte_budget(10, 32);
    stroke(
        &mut saturated,
        Tool::Pencil,
        Point::new(0, 0),
        Point::new(0, 0),
    );
    stroke(
        &mut saturated,
        Tool::Pencil,
        Point::new(1, 1),
        Point::new(1, 1),
    );
    assert_eq!(saturated.history.retained_bytes(), 32);
    assert_eq!(
        saturated.history.jump_outgoing_index(&saturated.canvas, 0),
        Some(2)
    );
    assert!(saturated.jump_to_history_state(0));
    assert_eq!(
        saturated.history_flash_at(0.0).map(|f| f.0),
        Some((0, 0, 2, 2))
    );
    assert_eq!(
        saturated.history.jump_outgoing_index(&saturated.canvas, 2),
        Some(0)
    );
    assert!(saturated.jump_to_history_state(2));
    assert_eq!(
        saturated.history_flash_at(0.0).map(|f| f.0),
        Some((0, 0, 2, 2))
    );
}

#[test]
fn stroke_that_never_reaches_the_canvas_leaves_history_untouched() {
    // Two small edits, then a canvas too large for the 64-byte history budget:
    // recording any edit on it drops the undo history.
    let mut state = small_state(4, 1);
    state.history = crust_core::History::with_byte_budget(8, 64);
    stroke(&mut state, Tool::Pencil, Point::new(0, 0), Point::new(0, 0));
    stroke(&mut state, Tool::Pencil, Point::new(1, 0), Point::new(1, 0));
    state
        .history
        .push_labeled(&state.canvas.clone(), "Resize Canvas");
    state.canvas.resize(8, 4, Color::WHITE).unwrap();
    assert_eq!(state.history.undo_len(), 3);
    let revision = state.history.revision();
    let before = state.canvas.clone();

    // A stroke entirely outside the canvas changes nothing and records nothing.
    stroke(
        &mut state,
        Tool::Pencil,
        Point::new(-50, -50),
        Point::new(-40, -50),
    );
    assert_eq!(state.canvas, before);
    assert_eq!(state.history.revision(), revision);
    assert_eq!(state.history.undo_len(), 3);

    // A stroke that starts outside and enters records one state, taken before
    // its first pixel, so a single undo removes the whole stroke.
    let mut state = small_state(8, 4);
    let before = state.canvas.clone();
    let revision = state.history.revision();
    state.set_tool(Tool::Pencil);
    state.begin_stroke(Point::new(-50, 0), PointerButton::Primary);
    state.continue_stroke(Point::new(-40, 0));
    assert_eq!(state.history.revision(), revision);
    assert!(!state.history.can_undo());
    state.continue_stroke(Point::new(2, 0));
    state.continue_stroke(Point::new(3, 0));
    state.end_stroke();
    assert_ne!(state.canvas, before);
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(state.history_state_title(state.history.cursor()), "Pencil");
    assert!(state.undo());
    assert_eq!(state.canvas, before);
}

#[test]
fn stroke_whose_brush_overlaps_an_edge_from_outside_is_recorded() {
    // An 8 px stamp covers offsets -3..=4 around its center.
    for tool in [Tool::Pencil, Tool::Eraser] {
        let mut state = small_state(8, 8);
        state.set_secondary_color(Color::BLUE);
        state.set_tool(tool);
        state.set_brush_size(8);
        let blank = state.canvas.clone();

        // Centered 5 px left of the canvas, or 3 px past its right edge: no overlap.
        for x in [-5, 11] {
            state.begin_stroke(Point::new(x, 4), PointerButton::Primary);
            state.end_stroke();
        }
        assert_eq!(state.canvas, blank);
        assert!(!state.history.can_undo());

        // Centered 3 px left of the canvas: the stamp reaches columns 0 and 1.
        let button = if tool == Tool::Eraser {
            PointerButton::Secondary
        } else {
            PointerButton::Primary
        };
        state.begin_stroke(Point::new(-3, 4), button);
        state.end_stroke();
        assert_ne!(state.canvas, blank, "{tool:?}");
        assert_eq!(state.history.undo_len(), 1);
        assert!(state.undo());
        assert_eq!(state.canvas, blank);

        // Just past the right edge, still overlapping the last column.
        state.begin_stroke(Point::new(10, 4), button);
        state.end_stroke();
        assert_eq!(state.history.undo_len(), 1);
    }
}

#[test]
fn large_round_brush_clipping_only_corner_bbox_leaves_history_untouched() {
    let mut state = small_state(16, 16);
    state.set_tool(Tool::Pencil);
    state.set_brush_size(20);
    let blank = state.canvas.clone();
    let revision = state.history.revision();

    // Size-20 bounding box at (-8, -8) overlaps (0, 0), yet the round stamp paints nothing.
    stroke(
        &mut state,
        Tool::Pencil,
        Point::new(-8, -8),
        Point::new(-8, -8),
    );
    assert_eq!(state.canvas, blank);
    assert_eq!(state.history.revision(), revision);
    assert!(!state.history.can_undo());

    // Moving one pixel closer at (-7, -7) reaches (0, 0) and records one undoable snapshot.
    stroke(
        &mut state,
        Tool::Pencil,
        Point::new(-7, -7),
        Point::new(-7, -7),
    );
    assert_ne!(state.canvas, blank);
    assert_eq!(state.history.undo_len(), 1);
    assert!(state.undo());
    assert_eq!(state.canvas, blank);

    // Near-edge segment truly grazing (0, 0) must record one undoable snapshot.
    let mut edge = small_state(16, 16);
    let edge_blank = edge.canvas.clone();
    edge.set_tool(Tool::Pencil);
    edge.set_brush_size(1);
    edge.begin_stroke(Point::new(-11, 0), PointerButton::Primary);
    edge.continue_stroke(Point::new(12, -1));
    edge.end_stroke();
    assert_ne!(edge.canvas, edge_blank);
    assert_eq!(edge.history.undo_len(), 1);
    assert!(edge.undo());
    assert_eq!(edge.canvas, edge_blank);

    // `(-13, 0) -> (10, -2)` misses the canvas under true unclipped Bresenham phase.
    edge.begin_stroke(Point::new(-13, 0), PointerButton::Primary);
    edge.continue_stroke(Point::new(10, -2));
    edge.end_stroke();
    assert_eq!(edge.canvas, edge_blank);
    assert_eq!(edge.history.undo_len(), 0);
}
