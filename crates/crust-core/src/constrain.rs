//! `Shift`-key shape constraints: squares, circles, and 45-degree lines.

use crate::canvas::Point;
use crate::tools::Tool;

/// Returns the endpoint a shape drag from `start` to `end` uses while `Shift` is held.
///
/// - [`Tool::Rect`] and [`Tool::Ellipse`]: both spans become `max(|dx|, |dy|)`, so the
///   bounding box is a square and the ellipse a circle. Each axis keeps the sign of its
///   delta; a zero delta grows in the positive direction.
/// - [`Tool::Line`]: the endpoint snaps to the nearest 45-degree direction. Angles below
///   22.5 degrees become horizontal, angles above 67.5 degrees vertical, and the rest a
///   diagonal of span `max(|dx|, |dy|)`.
/// - Every other tool: `end` is returned unchanged.
///
/// A zero-length drag returns `start`. Coordinates that would leave the `i32` range
/// saturate at `i32::MIN` or `i32::MAX`.
#[must_use]
pub fn constrain_shape_end(tool: Tool, start: Point, end: Point) -> Point {
    match tool {
        Tool::Rect | Tool::Ellipse => square_end(start, end),
        Tool::Line => snap_line_end(start, end),
        Tool::Pencil | Tool::Eraser | Tool::Fill | Tool::Eyedropper | Tool::Select | Tool::Text => {
            end
        }
    }
}

/// Moves `end` so both spans from `start` equal the larger absolute delta.
fn square_end(start: Point, end: Point) -> Point {
    let dx = i64::from(end.x) - i64::from(start.x);
    let dy = i64::from(end.y) - i64::from(start.y);
    let span = dx.abs().max(dy.abs());
    Point::new(step(start.x, dx, span), step(start.y, dy, span))
}

/// Snaps `end` to the nearest horizontal, vertical, or diagonal direction from `start`.
fn snap_line_end(start: Point, end: Point) -> Point {
    let ax = (i128::from(end.x) - i128::from(start.x)).abs();
    let ay = (i128::from(end.y) - i128::from(start.y)).abs();
    // With s = |dx| + |dy|, |dy| < tan(22.5°)·|dx| = (√2 - 1)·|dx| is equivalent to
    // s² < 2·dx², which keeps the comparison exact in integers.
    let s_sq = (ax + ay) * (ax + ay);
    if s_sq < 2 * ax * ax {
        Point::new(end.x, start.y)
    } else if s_sq < 2 * ay * ay {
        Point::new(start.x, end.y)
    } else {
        square_end(start, end)
    }
}

/// Offsets `origin` by `span` in the direction of `delta` (positive when `delta == 0`).
fn step(origin: i32, delta: i64, span: i64) -> i32 {
    let signed = if delta < 0 { -span } else { span };
    let value = i64::from(origin) + signed;
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

#[cfg(test)]
mod tests {
    use super::constrain_shape_end;
    use crate::canvas::Point;
    use crate::tools::Tool;

    const ORIGIN: Point = Point::new(10, 10);

    #[test]
    fn rect_and_ellipse_form_squares_in_every_quadrant() {
        for tool in [Tool::Rect, Tool::Ellipse] {
            for (end, expected) in [
                (Point::new(18, 13), Point::new(18, 18)),
                (Point::new(13, 18), Point::new(18, 18)),
                (Point::new(2, 13), Point::new(2, 18)),
                (Point::new(7, 2), Point::new(2, 2)),
                (Point::new(15, 0), Point::new(20, 0)),
                (Point::new(14, 14), Point::new(14, 14)),
            ] {
                let got = constrain_shape_end(tool, ORIGIN, end);
                assert_eq!(got, expected, "{tool:?} {end:?}");
                assert_eq!((got.x - ORIGIN.x).abs(), (got.y - ORIGIN.y).abs());
            }
        }
    }

    #[test]
    fn square_zero_delta_axes_grow_positive_and_zero_length_returns_start() {
        assert_eq!(
            constrain_shape_end(Tool::Rect, ORIGIN, Point::new(4, 10)),
            Point::new(4, 16)
        );
        assert_eq!(
            constrain_shape_end(Tool::Ellipse, ORIGIN, Point::new(10, 3)),
            Point::new(17, 3)
        );
        for tool in [Tool::Rect, Tool::Ellipse, Tool::Line] {
            assert_eq!(constrain_shape_end(tool, ORIGIN, ORIGIN), ORIGIN);
        }
    }

    #[test]
    fn line_snaps_to_all_eight_compass_directions() {
        for (end, expected) in [
            (Point::new(20, 11), Point::new(20, 10)),
            (Point::new(0, 9), Point::new(0, 10)),
            (Point::new(11, 20), Point::new(10, 20)),
            (Point::new(9, 0), Point::new(10, 0)),
            (Point::new(19, 17), Point::new(19, 19)),
            (Point::new(1, 3), Point::new(1, 1)),
            (Point::new(3, 19), Point::new(1, 19)),
            (Point::new(18, 2), Point::new(18, 2)),
        ] {
            assert_eq!(
                constrain_shape_end(Tool::Line, ORIGIN, end),
                expected,
                "{end:?}"
            );
        }
    }

    #[test]
    fn line_snap_respects_the_22_5_degree_boundaries() {
        // tan(22.5°) ≈ 0.4142: 41/100 stays horizontal, 42/100 turns diagonal.
        let start = Point::new(0, 0);
        assert_eq!(
            constrain_shape_end(Tool::Line, start, Point::new(100, 41)),
            Point::new(100, 0)
        );
        assert_eq!(
            constrain_shape_end(Tool::Line, start, Point::new(100, 42)),
            Point::new(100, 100)
        );
        assert_eq!(
            constrain_shape_end(Tool::Line, start, Point::new(-41, -100)),
            Point::new(0, -100)
        );
        assert_eq!(
            constrain_shape_end(Tool::Line, start, Point::new(-42, -100)),
            Point::new(-100, -100)
        );
    }

    #[test]
    fn non_shape_tools_return_end_unchanged() {
        let end = Point::new(23, -4);
        for tool in [
            Tool::Pencil,
            Tool::Eraser,
            Tool::Fill,
            Tool::Eyedropper,
            Tool::Select,
            Tool::Text,
        ] {
            assert_eq!(constrain_shape_end(tool, ORIGIN, end), end);
        }
    }

    #[test]
    fn extreme_coordinates_saturate_without_overflow() {
        let start = Point::new(i32::MAX - 5, i32::MIN + 5);
        assert_eq!(
            constrain_shape_end(Tool::Rect, start, Point::new(i32::MAX, i32::MAX)),
            Point::new(i32::MAX, i32::MAX)
        );
        assert_eq!(
            constrain_shape_end(Tool::Ellipse, start, Point::new(i32::MIN, i32::MIN)),
            Point::new(i32::MIN, i32::MIN)
        );
        assert_eq!(
            constrain_shape_end(
                Tool::Line,
                Point::new(i32::MIN, i32::MIN),
                Point::new(i32::MAX, i32::MAX)
            ),
            Point::new(i32::MAX, i32::MAX)
        );
    }
}
