use crust_core::{Canvas, Color, Point, StrokeStyle, Tool};

use super::small_state;
use crate::state::{PaintAppState, PointerButton};

const START: Point = Point::new(2, 2);

fn preview_canvas(state: &mut PaintAppState) -> Canvas {
    let (w, h) = (state.canvas.width(), state.canvas.height());
    Canvas::from_rgba(w, h, state.display_rgba().to_vec()).unwrap()
}

fn expected_shape(tool: Tool, end: Point) -> Canvas {
    let mut canvas = Canvas::new(16, 16, Color::WHITE).unwrap();
    let style = StrokeStyle::default();
    match tool {
        Tool::Line => canvas.draw_line(START, end, Color::BLACK, style),
        Tool::Rect => canvas.draw_rect(START, end, Color::BLACK, style),
        Tool::Ellipse => canvas.draw_ellipse(START, end, Color::BLACK, style),
        _ => unreachable!("only shape tools are drawn"),
    }
    canvas
}

#[test]
fn shift_held_preview_matches_committed_square_circle_and_line() {
    for (tool, raw_end, constrained_end) in [
        (Tool::Rect, Point::new(10, 5), Point::new(10, 10)),
        (Tool::Ellipse, Point::new(5, 12), Point::new(12, 12)),
        (Tool::Line, Point::new(12, 4), Point::new(12, 2)),
    ] {
        let mut state = small_state(16, 16);
        state.set_tool(tool);
        assert!(!state.set_shape_constraint(true));
        state.begin_stroke(START, PointerButton::Primary);
        state.continue_stroke(raw_end);

        let expected = expected_shape(tool, constrained_end);
        let preview = preview_canvas(&mut state);
        assert_eq!(preview.as_rgba(), expected.as_rgba(), "{tool:?} preview");
        assert!(!state.canvas.is_dirty());

        state.end_stroke();
        assert_eq!(
            state.canvas.as_rgba(),
            expected.as_rgba(),
            "{tool:?} commit"
        );
        assert_eq!(state.canvas.as_rgba(), preview.as_rgba());
        assert!(state.history.can_undo());
    }
}

#[test]
fn shift_constrained_shapes_have_equal_spans_and_snapped_lines() {
    let mut state = small_state(16, 16);
    state.set_shape_constraint(true);
    state.set_tool(Tool::Rect);
    state.begin_stroke(START, PointerButton::Primary);
    state.continue_stroke(Point::new(10, 5));
    state.end_stroke();
    for corner in [(2, 2), (10, 2), (2, 10), (10, 10)] {
        assert_eq!(
            state.canvas.get_pixel(corner.0, corner.1),
            Some(Color::BLACK)
        );
    }
    assert_eq!(state.canvas.get_pixel(2, 11), Some(Color::WHITE));

    let mut line = small_state(16, 16);
    line.set_shape_constraint(true);
    line.set_tool(Tool::Line);
    line.begin_stroke(START, PointerButton::Primary);
    line.continue_stroke(Point::new(9, 12));
    line.end_stroke();
    for i in 0..=7 {
        assert_eq!(line.canvas.get_pixel(2 + i, 2 + i), Some(Color::BLACK));
    }
    assert_eq!(line.canvas.get_pixel(9, 12), Some(Color::WHITE));
}

#[test]
fn drags_without_shift_stay_unconstrained() {
    for tool in [Tool::Rect, Tool::Ellipse, Tool::Line] {
        let raw_end = Point::new(10, 5);
        let mut state = small_state(16, 16);
        state.set_tool(tool);
        state.begin_stroke(START, PointerButton::Primary);
        state.continue_stroke(raw_end);
        let expected = expected_shape(tool, raw_end);
        assert_eq!(preview_canvas(&mut state).as_rgba(), expected.as_rgba());
        state.end_stroke();
        assert_eq!(state.canvas.as_rgba(), expected.as_rgba(), "{tool:?}");
    }
}

#[test]
fn toggling_shift_mid_drag_refreshes_the_preview() {
    let mut state = small_state(16, 16);
    state.texture_dirty = false;
    assert!(!state.set_shape_constraint(true));
    assert!(!state.texture_dirty);
    assert!(!state.set_shape_constraint(false));

    state.set_tool(Tool::Rect);
    state.begin_stroke(START, PointerButton::Primary);
    state.continue_stroke(Point::new(10, 5));
    let free = expected_shape(Tool::Rect, Point::new(10, 5));
    let square = expected_shape(Tool::Rect, Point::new(10, 10));
    assert_eq!(preview_canvas(&mut state).as_rgba(), free.as_rgba());

    state.texture_dirty = false;
    assert!(state.set_shape_constraint(true));
    assert!(state.texture_dirty);
    assert_eq!(preview_canvas(&mut state).as_rgba(), square.as_rgba());

    state.texture_dirty = false;
    assert!(!state.set_shape_constraint(true));
    assert!(!state.texture_dirty);

    assert!(state.set_shape_constraint(false));
    assert!(state.texture_dirty);
    assert_eq!(preview_canvas(&mut state).as_rgba(), free.as_rgba());

    state.end_stroke();
    assert_eq!(state.canvas.as_rgba(), free.as_rgba());
}
