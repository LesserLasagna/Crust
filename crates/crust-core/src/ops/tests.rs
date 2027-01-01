use super::*;
use crate::color::{DEFAULT_PRIMARY_COLOR, DEFAULT_SECONDARY_COLOR};
use crate::text::{GLYPH_HEIGHT, font_size_for_scale};
use crate::tools::BrushTip;

#[test]
fn ops_enum_wire_and_tool_roundtrips() {
    for tool in StrokeTool::ALL {
        assert_eq!(StrokeTool::from_wire(tool.as_str()), Some(tool));
    }
    assert_eq!(StrokeTool::from_wire("brush"), None);
    assert_eq!(StrokeTool::Pencil.to_tool(), Tool::Pencil);
    assert_eq!(StrokeTool::Eraser.to_tool(), Tool::Eraser);
    assert_eq!(
        StrokeTool::Pencil.default_color(Color::RED, Color::BLUE),
        Color::RED
    );
    assert_eq!(
        StrokeTool::Eraser.default_color(Color::RED, Color::BLUE),
        Color::BLUE
    );

    for kind in ShapeKind::ALL {
        assert_eq!(ShapeKind::from_wire(kind.as_str()), Some(kind));
        assert_eq!(ShapeKind::from_tool(kind.to_tool()), Some(kind));
    }
    assert_eq!(ShapeKind::from_wire("triangle"), None);
    for non_shape in [
        Tool::Pencil,
        Tool::Eraser,
        Tool::Fill,
        Tool::Eyedropper,
        Tool::Select,
        Tool::Text,
    ] {
        assert_eq!(ShapeKind::from_tool(non_shape), None);
    }

    for mode in FillMode::ALL {
        assert_eq!(FillMode::from_wire(mode.as_str()), Some(mode));
    }
    assert_eq!(FillMode::from_wire("striped"), None);
    assert_eq!(FillMode::from_filled(false), FillMode::Outline);
    assert_eq!(FillMode::from_filled(true), FillMode::Filled);
}

#[test]
fn shape_params_resolve_matches_fill_mode_defaults() {
    let from = Point::new(1, 2);
    let to = Point::new(9, 8);

    let outline = ShapeParams::resolve(
        ShapeKind::Rect,
        from,
        to,
        2,
        FillMode::Outline,
        None,
        None,
        Color::RED,
        Color::YELLOW,
    );
    assert_eq!(outline.outline_color, Color::RED);
    assert_eq!(outline.interior_color, Color::RED);

    let filled = ShapeParams::resolve(
        ShapeKind::Rect,
        from,
        to,
        1,
        FillMode::Filled,
        Some(Color::BLUE),
        None,
        Color::RED,
        Color::YELLOW,
    );
    assert_eq!(filled.outline_color, Color::BLUE);
    assert_eq!(filled.interior_color, Color::BLUE);

    let both = ShapeParams::resolve(
        ShapeKind::Ellipse,
        from,
        to,
        3,
        FillMode::Both,
        None,
        None,
        Color::RED,
        Color::YELLOW,
    );
    assert_eq!(both.outline_color, Color::RED);
    assert_eq!(both.interior_color, Color::YELLOW);

    let explicit = ShapeParams::resolve(
        ShapeKind::Ellipse,
        from,
        to,
        1,
        FillMode::Both,
        Some(Color::GREEN),
        Some(Color::MAGENTA),
        Color::RED,
        Color::YELLOW,
    );
    assert_eq!(explicit.outline_color, Color::GREEN);
    assert_eq!(explicit.interior_color, Color::MAGENTA);
}

#[test]
fn stroke_polyline_reach_and_draw_stroke_cover_empty_single_and_multi() {
    let mut canvas = Canvas::new(16, 16, DEFAULT_SECONDARY_COLOR).unwrap();
    let style = StrokeStyle::new(3, false).with_tip(BrushTip::Diamond);

    assert!(!canvas.stroke_polyline_reaches_canvas(&[], style));
    canvas.draw_stroke(&[], DEFAULT_PRIMARY_COLOR, style);
    assert!(!canvas.is_dirty());

    assert!(!canvas.stroke_polyline_reaches_canvas(&[Point::new(-20, -20)], style));
    assert!(
        canvas.stroke_polyline_reaches_canvas(&[Point::new(-20, -20), Point::new(5, 5)], style)
    );

    let single = [Point::new(2, 2)];
    canvas.draw_stroke(&single, Color::RED, style);
    assert_eq!(canvas.get_pixel(2, 2), Some(Color::RED));
    assert_eq!(canvas.get_pixel(3, 3), Some(DEFAULT_SECONDARY_COLOR));

    let mut expected = Canvas::new(16, 16, DEFAULT_SECONDARY_COLOR).unwrap();
    let pts = [Point::new(4, 10), Point::new(10, 10), Point::new(10, 14)];
    expected.draw_brush_stamp_styled(pts[0], Color::BLUE, style);
    expected.draw_line(pts[0], pts[1], Color::BLUE, style);
    expected.draw_line(pts[1], pts[2], Color::BLUE, style);

    let mut actual = Canvas::new(16, 16, DEFAULT_SECONDARY_COLOR).unwrap();
    actual.draw_stroke(&pts, Color::BLUE, style);
    assert_eq!(actual.as_rgba(), expected.as_rgba());
}

#[test]
fn draw_shape_renders_interior_before_outline_for_both_modes() {
    let mut rect_canvas = Canvas::new(16, 16, Color::WHITE).unwrap();
    rect_canvas.draw_shape(ShapeParams::resolve(
        ShapeKind::Rect,
        Point::new(2, 2),
        Point::new(10, 10),
        2,
        FillMode::Both,
        Some(Color::RED),
        Some(Color::GREEN),
        DEFAULT_PRIMARY_COLOR,
        DEFAULT_SECONDARY_COLOR,
    ));
    assert_eq!(rect_canvas.get_pixel(2, 2), Some(Color::RED));
    assert_eq!(rect_canvas.get_pixel(6, 6), Some(Color::GREEN));

    let mut ellipse_canvas = Canvas::new(20, 20, Color::WHITE).unwrap();
    ellipse_canvas.draw_shape(ShapeParams::resolve(
        ShapeKind::Ellipse,
        Point::new(2, 2),
        Point::new(16, 16),
        2,
        FillMode::Both,
        Some(Color::BLUE),
        Some(Color::CYAN),
        DEFAULT_PRIMARY_COLOR,
        DEFAULT_SECONDARY_COLOR,
    ));
    assert_eq!(ellipse_canvas.get_pixel(9, 2), Some(Color::BLUE));
    assert_eq!(ellipse_canvas.get_pixel(9, 9), Some(Color::CYAN));

    let mut line_canvas = Canvas::new(10, 10, Color::WHITE).unwrap();
    line_canvas.draw_shape(ShapeParams::resolve(
        ShapeKind::Line,
        Point::new(1, 1),
        Point::new(8, 1),
        1,
        FillMode::Filled,
        Some(Color::MAGENTA),
        Some(Color::GREEN),
        DEFAULT_PRIMARY_COLOR,
        DEFAULT_SECONDARY_COLOR,
    ));
    assert_eq!(line_canvas.get_pixel(4, 1), Some(Color::MAGENTA));
}

#[test]
fn place_canvas_expands_composites_clips_and_rejects_invalid_origin() {
    let mut base = Canvas::new(8, 8, Color::WHITE).unwrap();
    let overlay = Canvas::new(12, 10, Color::rgba(255, 0, 0, 128)).unwrap();

    let before = base.as_rgba().to_vec();
    let err = base.place_canvas(&overlay, Point::new(12, 0), Color::YELLOW);
    assert!(err.is_err());
    assert_eq!(base.width(), 8);
    assert_eq!(base.height(), 8);
    assert_eq!(base.as_rgba(), before.as_slice());

    base.place_canvas(&overlay, Point::new(2, 2), Color::YELLOW)
        .unwrap();
    assert_eq!(base.width(), 12);
    assert_eq!(base.height(), 10);
    assert_eq!(base.get_pixel(0, 9), Some(Color::YELLOW));
    // Semi-transparent red over white blends to pinkish red (r=255, g=127, b=127, a=255).
    let blended = base.get_pixel(5, 5).unwrap();
    assert_eq!(blended.r, 255);
    assert!(blended.g < 200 && blended.g > 100);
    assert_eq!(blended.a, 255);

    // Negative origin clips without expanding when overlay dimensions fit within base.
    let small = Canvas::new(4, 4, Color::rgba(0, 0, 255, 128)).unwrap();
    let mut clipped = Canvas::new(4, 4, Color::WHITE).unwrap();
    clipped
        .place_canvas(&small, Point::new(-2, 1), Color::YELLOW)
        .unwrap();
    assert_eq!(clipped.width(), 4);
    assert_eq!(clipped.height(), 4);
    assert_eq!(clipped.get_pixel(0, 0), Some(Color::WHITE));
    assert!(clipped.get_pixel(0, 2).unwrap().b == 255 && clipped.get_pixel(0, 2).unwrap().r < 200);

    // Direct apply_placement_patch honors composite_alpha=false (opaque blit).
    let patch = small.to_selection_buffer().unwrap();
    clipped.apply_placement_patch(Point::new(0, 0), &patch, false);
    assert_eq!(clipped.get_pixel(0, 0), Some(Color::rgba(0, 0, 255, 128)));
}

#[test]
fn expand_for_placement_never_crops_canvas_that_grew_after_planning() {
    let mut canvas = Canvas::new(8, 8, Color::WHITE).unwrap();
    let geom = compute_placement_geometry(8, 8, 12, 8, Point::new(0, 0)).unwrap();
    assert!(geom.needs_expand);
    canvas.resize(16, 8, Color::WHITE).unwrap();
    canvas.set_pixel(15, 0, Color::RED);

    canvas.expand_for_placement(geom, Color::YELLOW).unwrap();
    assert_eq!(canvas.width(), 16);
    assert_eq!(canvas.height(), 8);
    assert_eq!(canvas.get_pixel(15, 0), Some(Color::RED));
}

#[test]
fn expand_for_placement_expands_canvas_that_shrank_after_planning() {
    let mut canvas = Canvas::new(12, 8, Color::WHITE).unwrap();
    let overlay = Canvas::new(10, 8, Color::BLUE).unwrap();
    let geom = compute_placement_geometry(12, 8, 10, 8, Point::new(0, 0)).unwrap();
    assert!(!geom.needs_expand);
    canvas.resize(8, 8, Color::WHITE).unwrap();

    canvas.expand_for_placement(geom, Color::YELLOW).unwrap();
    assert_eq!(canvas.width(), 12);
    assert_eq!(canvas.height(), 8);
    let patch = overlay.to_selection_buffer().unwrap();
    canvas.apply_placement_patch(Point::new(0, 0), &patch, true);
    assert_eq!(canvas.get_pixel(8, 0), Some(Color::BLUE));
    assert_eq!(canvas.get_pixel(9, 0), Some(Color::BLUE));
}

#[test]
fn font_size_for_scale_uses_glyph_height() {
    assert_eq!(font_size_for_scale(0), 0);
    assert_eq!(font_size_for_scale(1), GLYPH_HEIGHT);
    assert_eq!(font_size_for_scale(3), 3 * GLYPH_HEIGHT);
    assert_eq!(font_size_for_scale(u32::MAX), u32::MAX);
}
