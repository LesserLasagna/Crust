use crust_core::{Canvas, Color, ImageTransform, Point, Tool};

use super::{small_state, unique_temp_path};
use crate::state::{ActiveModal, PaintAppState, PointerButton, ShortcutCommand};

const ORIGIN: Point = Point::new(2, 3);

fn text_state() -> PaintAppState {
    let mut state = small_state(40, 30);
    state.set_tool(Tool::Text);
    state.set_primary_color(Color::RED);
    state
}

fn open_entry(state: &mut PaintAppState, point: Point, text: &str) {
    state.begin_stroke(point, PointerButton::Primary);
    state.end_stroke();
    state.set_text_entry_text(text);
}

fn expected(state: &PaintAppState, point: Point, text: &str) -> Canvas {
    let mut canvas = state.canvas.clone();
    assert!(canvas.draw_text(point, text, Color::RED, state.font_size));
    canvas
}

#[test]
fn click_opens_an_entry_whose_preview_matches_the_single_snapshot_commit() {
    let mut state = text_state();
    let before = state.canvas.clone();
    open_entry(&mut state, ORIGIN, "Hey");
    {
        let entry = state.text_entry.as_ref().unwrap();
        assert_eq!(entry.origin, ORIGIN);
        assert_eq!(entry.text, "Hey");
    }

    let committed = expected(&state, ORIGIN, "Hey");
    assert_eq!(state.display_rgba(), committed.as_rgba());
    assert_eq!(state.canvas, before);
    assert!(!state.history.can_undo());

    state.handle_shortcut(ShortcutCommand::ConfirmSelection);
    assert!(state.text_entry.is_none());
    assert_eq!(state.canvas.as_rgba(), committed.as_rgba());
    assert!(state.canvas.is_dirty());
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(state.status_message, "Placed text");

    assert!(state.undo());
    assert_eq!(state.canvas, before);
    assert!(!state.history.can_undo());
}

#[test]
fn escape_cancels_the_entry_without_touching_canvas_or_history() {
    let mut state = text_state();
    open_entry(&mut state, ORIGIN, "Hey");
    state.texture_dirty = false;
    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert!(state.text_entry.is_none());
    assert!(state.texture_dirty);
    assert!(!state.canvas.is_dirty());
    assert!(!state.history.can_undo());
    assert_eq!(state.status_message, "Canceled text");
    let canvas = state.canvas.clone();
    assert_eq!(state.display_rgba(), canvas.as_rgba());

    state.cancel_text_entry();
    state.confirm_text_entry();
    assert_eq!(state.status_message, "Canceled text");
    assert!(!state.history.can_undo());
}

#[test]
fn empty_blank_and_offscreen_text_confirm_as_noops() {
    for (point, text) in [
        (ORIGIN, ""),
        (ORIGIN, "  "),
        (Point::new(500, 500), "Hey"),
        (Point::new(-200, 3), "Hey"),
    ] {
        let mut state = text_state();
        open_entry(&mut state, point, text);
        state.confirm_text_entry();
        assert!(state.text_entry.is_none());
        assert!(!state.canvas.is_dirty(), "{point:?} {text:?}");
        assert!(!state.history.can_undo());
        assert_eq!(state.status_message, "No text placed");
    }
}

#[test]
fn tool_switch_save_and_clicking_elsewhere_commit_the_entry() {
    let mut state = text_state();
    open_entry(&mut state, ORIGIN, "A");
    let first = expected(&state, ORIGIN, "A");
    open_entry(&mut state, Point::new(20, 10), "B");
    assert_eq!(state.canvas.as_rgba(), first.as_rgba());
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(
        state.text_entry.as_ref().unwrap().origin,
        Point::new(20, 10)
    );

    let second = expected(&state, Point::new(20, 10), "B");
    state.set_tool(Tool::Pencil);
    assert_eq!(state.canvas.as_rgba(), second.as_rgba());
    assert_eq!(state.history.undo_len(), 2);
    assert!(state.text_entry.is_none());

    let path = unique_temp_path("text_save");
    state.active_path = Some(path.clone());
    state.set_tool(Tool::Text);
    open_entry(&mut state, ORIGIN, "C");
    state.save();
    assert!(state.text_entry.is_none());
    assert_eq!(state.history.undo_len(), 3);
    assert!(!state.canvas.is_dirty());
    let saved = Canvas::load_png(&path).unwrap();
    assert_eq!(saved.as_rgba(), state.canvas.as_rgba());
    std::fs::remove_file(&path).unwrap();

    state.active_path = None;
    open_entry(&mut state, Point::new(20, 20), "D");
    state.open_save_as_modal();
    assert!(state.text_entry.is_none());
    assert_eq!(state.history.undo_len(), 4);
}

#[test]
fn undo_redo_and_canvas_actions_discard_the_entry() {
    let mut state = text_state();
    open_entry(&mut state, ORIGIN, "A");
    state.confirm_text_entry();
    let placed = state.canvas.clone();

    open_entry(&mut state, Point::new(20, 10), "B");
    assert!(state.undo());
    assert!(state.text_entry.is_none());
    assert!(!state.history.can_undo());
    assert!(state.redo());
    assert_eq!(state.canvas, placed);

    open_entry(&mut state, Point::new(20, 10), "B");
    state.apply_transform(ImageTransform::InvertColors);
    assert!(state.text_entry.is_none());
    assert_eq!(state.history.undo_len(), 2);

    open_entry(&mut state, Point::new(20, 10), "B");
    state.open_resize_modal();
    assert!(state.text_entry.is_none());
}

#[test]
fn secondary_clicks_are_ignored_and_font_size_is_normalized() {
    let mut state = text_state();
    state.begin_stroke(ORIGIN, PointerButton::Secondary);
    assert!(state.text_entry.is_none());
    assert_eq!(state.text_entry_outline_rect(), None);
    state.set_text_entry_text("ignored");
    assert!(state.text_entry.is_none());

    assert_eq!(state.font_size, 16);
    state.texture_dirty = false;
    state.set_font_size(30);
    assert_eq!(state.font_size, 24);
    assert!(!state.texture_dirty);
    state.set_font_size(0);
    assert_eq!(state.font_size, 8);
    state.set_font_size(999);
    assert_eq!(state.font_size, 128);

    state.set_font_size(16);
    open_entry(&mut state, ORIGIN, "");
    assert_eq!(state.text_entry_outline_rect(), Some((2, 3, 10, 16)));
    state.texture_dirty = false;
    state.set_text_entry_text("");
    assert!(!state.texture_dirty);
    state.set_text_entry_text("Hi");
    assert!(state.texture_dirty);
    assert_eq!(state.text_entry_outline_rect(), Some((2, 3, 22, 16)));
    state.texture_dirty = false;
    state.set_font_size(16);
    assert!(!state.texture_dirty);
    state.set_font_size(32);
    assert!(state.texture_dirty);
    assert_eq!(state.text_entry_outline_rect(), Some((2, 3, 44, 32)));
}

#[test]
fn status_bar_shows_the_font_size_for_the_text_tool() {
    let mut state = text_state();
    state.set_font_size(40);
    assert!(state.status_bar_summary().contains(" · Text (40 px) · "));
    state.set_tool(Tool::Pencil);
    assert!(state.status_bar_summary().contains(" · Pencil (1 px) · "));
}

#[test]
fn same_color_text_is_a_noop_and_preserves_clean_state_and_redo() {
    // Same-color text on a clean white canvas must not mark dirty or push history.
    let mut state = text_state();
    state.set_primary_color(Color::WHITE);
    open_entry(&mut state, ORIGIN, "Same");
    state.confirm_text_entry();
    assert!(state.text_entry.is_none());
    assert!(!state.canvas.is_dirty());
    assert_eq!(state.history.undo_len(), 0);
    assert_eq!(state.status_message, "No text placed");

    // Undoing a colored edit then confirming white text on the white canvas keeps redo intact.
    state.set_primary_color(Color::BLACK);
    open_entry(&mut state, ORIGIN, "Hi");
    state.confirm_text_entry();
    assert_eq!(state.history.undo_len(), 1);
    assert!(state.undo());
    assert!(!state.canvas.is_dirty());
    assert!(state.history.can_redo());

    state.set_primary_color(Color::WHITE);
    open_entry(&mut state, ORIGIN, "White");
    state.confirm_text_entry();
    assert!(state.text_entry.is_none());
    assert!(!state.canvas.is_dirty());
    assert_eq!(state.history.undo_len(), 0);
    assert!(state.history.can_redo());
    assert_eq!(state.status_message, "No text placed");
    assert!(state.redo());
}

#[test]
fn reselecting_text_and_color_changes_preserve_and_refresh_the_draft() {
    let mut state = text_state();
    open_entry(&mut state, ORIGIN, "Hi");
    let first_id = state.text_entry.as_ref().unwrap().id;

    // Reselecting Text must not commit the draft.
    state.set_tool(Tool::Text);
    assert_eq!(state.text_entry.as_ref().unwrap().text, "Hi");
    assert!(!state.canvas.is_dirty());
    assert!(!state.history.can_undo());

    // Changing or swapping the foreground color refreshes texture_dirty.
    state.texture_dirty = false;
    state.set_primary_color(Color::BLUE);
    assert!(state.texture_dirty);
    state.texture_dirty = false;
    state.swap_colors();
    assert!(state.texture_dirty);

    // Reopening at the exact same pixel produces a distinct entry identity.
    open_entry(&mut state, ORIGIN, "New");
    assert_ne!(state.text_entry.as_ref().unwrap().id, first_id);

    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert!(state.text_entry.is_none());
}

#[test]
fn modal_blocks_opening_text_entry_and_new_canvas_clears_draft() {
    let mut state = text_state();
    state.open_new_modal();
    assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));
    state.begin_stroke(ORIGIN, PointerButton::Primary);
    assert!(state.text_entry.is_none());

    state.modal = ActiveModal::None;
    open_entry(&mut state, ORIGIN, "Stale");
    assert!(state.text_entry.is_some());
    state.modal = ActiveModal::NewCanvas {
        width_text: "10".to_owned(),
        height_text: "10".to_owned(),
        error: None,
    };
    state.confirm_new_canvas();
    assert!(state.text_entry.is_none());
    assert_eq!(state.canvas.width(), 10);
}

#[test]
fn multiline_aligned_and_outlined_text_previews_and_commits_with_single_undo() {
    use crust_core::{TextAlign, TextStyle};

    let mut state = small_state(64, 48);
    state.set_tool(Tool::Text);
    state.set_primary_color(Color::WHITE);
    let before = state.canvas.clone();

    open_entry(&mut state, Point::new(4, 4), "HI\nW");
    state.set_text_entry_color(Color::YELLOW);
    state.set_text_entry_align(TextAlign::Center);
    state.set_text_entry_outline_width(2);
    state.set_text_entry_outline_color(Color::BLACK);

    let style = TextStyle {
        color: Color::YELLOW,
        font_size: state.font_size,
        align: TextAlign::Center,
        outline_width: 2,
        outline_color: Color::BLACK,
    };
    let mut expected_canvas = before.clone();
    assert!(expected_canvas.draw_text_styled(Point::new(4, 4), "HI\nW", style));
    assert_eq!(state.display_rgba(), expected_canvas.as_rgba());
    assert!(!state.canvas.is_dirty());
    assert!(!state.history.can_undo());

    state.confirm_text_entry();
    assert_eq!(state.canvas.as_rgba(), expected_canvas.as_rgba());
    assert_eq!(state.history.undo_len(), 1);
    assert!(state.undo());
    assert_eq!(state.canvas, before);
}

#[test]
fn dragging_inside_text_preview_repositions_origin_without_committing() {
    let mut state = small_state(64, 48);
    state.set_tool(Tool::Text);
    open_entry(&mut state, Point::new(4, 4), "HI");

    // Drag inside the preview bounding box from (5, 5) to (12, 10) -> delta (+7, +5).
    state.begin_stroke(Point::new(5, 5), PointerButton::Primary);
    state.continue_stroke(Point::new(12, 10));
    state.end_stroke();

    let entry = state.text_entry.as_ref().expect("entry remains open");
    assert_eq!(entry.origin, Point::new(11, 9));
    assert!(!state.canvas.is_dirty());
    assert!(!state.history.can_undo());

    // Clicking outside commits at (11, 9) and opens a new entry.
    state.begin_stroke(Point::new(50, 40), PointerButton::Primary);
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(
        state.text_entry.as_ref().unwrap().origin,
        Point::new(50, 40)
    );
}

#[test]
fn outline_pixels_extend_placement_rect_and_allow_drag_without_changing_empty_bounds() {
    let mut state = small_state(64, 48);
    state.set_tool(Tool::Text);
    open_entry(&mut state, Point::new(20, 20), "");
    state.set_text_entry_outline_width(2);

    // Empty draft retains minimum unpadded glyph bounds at (20, 20).
    let empty_rect = state.text_entry_outline_rect().unwrap();
    assert_eq!((empty_rect.0, empty_rect.1), (20, 20));

    // Non-empty "E" with outline_width = 2 extends left and up by 2 px to (18, 18).
    state.set_text_entry_text("E");
    let padded_rect = state.text_entry_outline_rect().unwrap();
    assert_eq!((padded_rect.0, padded_rect.1), (18, 18));
    assert!(state.text_entry_contains(Point::new(18, 20)));
    assert!(state.text_entry_contains(Point::new(20, 18)));

    // Grabbing the visible outline at (18, 20) drags instead of committing.
    state.begin_stroke(Point::new(18, 20), PointerButton::Primary);
    state.continue_stroke(Point::new(25, 24));
    state.end_stroke();
    assert_eq!(
        state.text_entry.as_ref().unwrap().origin,
        Point::new(27, 24)
    );
    assert!(!state.history.can_undo());
}

#[test]
fn escape_during_movetext_before_delta_clears_drag_so_release_does_not_reopen() {
    let mut state = small_state(64, 48);
    state.set_tool(Tool::Text);
    open_entry(&mut state, Point::new(4, 4), "HI");

    state.begin_stroke(Point::new(5, 5), PointerButton::Primary);
    state.cancel_selection_or_drag();
    assert!(state.text_entry.is_none());
    assert_eq!(state.status_message, "Canceled text");

    // Mouse release after Escape must not reopen an empty draft or clobber status.
    state.end_stroke();
    assert!(state.text_entry.is_none());
    assert_eq!(state.status_message, "Canceled text");
}

#[test]
fn reselecting_current_toolbar_primary_color_recolors_diverged_text_draft() {
    let mut state = small_state(64, 48);
    state.set_tool(Tool::Text);
    state.set_primary_color(Color::BLACK);
    open_entry(&mut state, Point::new(4, 4), "HI");

    state.set_text_entry_color(Color::RED);
    assert_eq!(state.text_entry.as_ref().unwrap().color, Color::RED);
    state.texture_dirty = false;

    // Toolbar primary_color is still BLACK; clicking BLACK palette swatch must recolor draft.
    state.set_primary_color(Color::BLACK);
    assert_eq!(state.text_entry.as_ref().unwrap().color, Color::BLACK);
    assert!(state.texture_dirty);
}
