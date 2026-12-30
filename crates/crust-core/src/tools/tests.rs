use std::ops::ControlFlow;

use super::{
    BrushTip, StrokeStyle, Tool, brush_stamp_bounds, for_each_brush_stamp_pixel,
    for_each_line_point,
};
use crate::canvas::{Canvas, Point};
use crate::color::Color;

fn count_color(canvas: &Canvas, target: Color) -> usize {
    let mut count = 0;
    for y in 0..i32::try_from(canvas.height()).unwrap() {
        for x in 0..i32::try_from(canvas.width()).unwrap() {
            if canvas.get_pixel(x, y) == Some(target) {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn stroke_style_clamping_and_defaults() {
    assert_eq!(Tool::default(), Tool::Pencil);
    let default_style = StrokeStyle::default();
    assert_eq!(default_style.size, 1);
    assert!(!default_style.filled);

    let clamped = StrokeStyle::new(0, true);
    assert_eq!(clamped.size, 1);
    assert!(clamped.filled);
    assert_eq!(clamped.effective_size(), 1);

    let direct_zero = StrokeStyle {
        size: 0,
        filled: false,
        tip: BrushTip::Round,
    };
    assert_eq!(direct_zero.effective_size(), 1);
    assert_eq!(direct_zero.effective_stamp_size(), 1);
    assert_eq!(direct_zero.tip, BrushTip::Round);

    let pixel_with_size = StrokeStyle::new(7, false).with_tip(BrushTip::Pixel1px);
    assert_eq!(pixel_with_size.size, 7);
    assert_eq!(pixel_with_size.effective_size(), 7);
    assert_eq!(pixel_with_size.effective_stamp_size(), 1);
    assert_eq!(brush_stamp_bounds(pixel_with_size), (0, 0));
}

#[test]
fn brush_stamp_sizes_symmetry_and_offscreen() {
    for size in [1_u16, 2, 3, 5] {
        let mut canvas = Canvas::new(15, 15, Color::WHITE).unwrap();
        let center = Point::new(7, 7);
        canvas.draw_brush_stamp(center, Color::BLACK, size);
        assert_eq!(canvas.get_pixel(7, 7), Some(Color::BLACK));
        assert!(canvas.is_dirty());

        if size % 2 == 1 {
            for y in 0..15 {
                for x in 0..15 {
                    assert_eq!(
                        canvas.get_pixel(x, y),
                        canvas.get_pixel(14 - x, y),
                        "horizontal symmetry failed for size {size} at ({x}, {y})"
                    );
                    assert_eq!(
                        canvas.get_pixel(x, y),
                        canvas.get_pixel(x, 14 - y),
                        "vertical symmetry failed for size {size} at ({x}, {y})"
                    );
                }
            }
        }
    }

    // Size 5 excludes corners of 5x5 bounding box
    let mut c5 = Canvas::new(11, 11, Color::WHITE).unwrap();
    c5.draw_brush_stamp(Point::new(5, 5), Color::RED, 5);
    assert_eq!(c5.get_pixel(3, 3), Some(Color::WHITE));
    assert_eq!(c5.get_pixel(7, 7), Some(Color::WHITE));
    assert_eq!(c5.get_pixel(5, 3), Some(Color::RED));
    assert_eq!(c5.get_pixel(3, 5), Some(Color::RED));

    // Off-screen early return leaves canvas clean
    let mut off = Canvas::new(8, 8, Color::WHITE).unwrap();
    off.draw_brush_stamp(Point::new(-20, -20), Color::BLACK, 5);
    off.draw_brush_stamp(Point::new(50, 50), Color::BLACK, 5);
    assert!(!off.is_dirty());
}

#[test]
fn draw_line_orientations_continuity_and_extreme_clipping() {
    // Horizontal, vertical, diagonal, reverse
    let mut c = Canvas::new(10, 10, Color::WHITE).unwrap();
    c.draw_line(
        Point::new(1, 2),
        Point::new(8, 2),
        Color::RED,
        StrokeStyle::new(1, false),
    );
    for x in 1..=8 {
        assert_eq!(c.get_pixel(x, 2), Some(Color::RED));
    }

    c.draw_line(
        Point::new(5, 8),
        Point::new(5, 1),
        Color::BLUE,
        StrokeStyle::new(1, false),
    );
    for y in 1..=8 {
        assert_eq!(c.get_pixel(5, y), Some(Color::BLUE));
    }

    // Thick diagonal continuity (size 3)
    let mut diag = Canvas::new(20, 20, Color::WHITE).unwrap();
    diag.draw_line(
        Point::new(18, 2),
        Point::new(2, 18),
        Color::BLACK,
        StrokeStyle::new(3, false),
    );
    for i in 0..=16 {
        assert_eq!(diag.get_pixel(18 - i, 2 + i), Some(Color::BLACK));
    }

    // Completely off-screen segments (including axis-aligned) rejected cleanly
    let mut clean = Canvas::new(16, 16, Color::WHITE).unwrap();
    clean.draw_line(
        Point::new(-100, -100),
        Point::new(-50, 50),
        Color::RED,
        StrokeStyle::new(2, false),
    );
    clean.draw_line(
        Point::new(-50, 0),
        Point::new(-50, 10),
        Color::RED,
        StrokeStyle::new(1, false),
    );
    clean.draw_line(
        Point::new(0, -50),
        Point::new(10, -50),
        Color::RED,
        StrokeStyle::new(1, false),
    );
    clean.draw_line(
        Point::new(50, 0),
        Point::new(50, 10),
        Color::RED,
        StrokeStyle::new(1, false),
    );
    assert!(!clean.is_dirty());

    // Partial clip across right/bottom and left/top edges
    let mut partial = Canvas::new(10, 10, Color::WHITE).unwrap();
    partial.draw_line(
        Point::new(-20, 4),
        Point::new(30, 4),
        Color::RED,
        StrokeStyle::new(1, false),
    );
    partial.draw_line(
        Point::new(4, -20),
        Point::new(4, 30),
        Color::BLUE,
        StrokeStyle::new(1, false),
    );
    assert_eq!(partial.get_pixel(0, 4), Some(Color::RED));
    assert_eq!(partial.get_pixel(9, 4), Some(Color::RED));
    assert_eq!(partial.get_pixel(4, 0), Some(Color::BLUE));
    assert_eq!(partial.get_pixel(4, 9), Some(Color::BLUE));

    // Extreme coordinates clipped to canvas in bounded time
    let mut extreme = Canvas::new(32, 32, Color::WHITE).unwrap();
    extreme.draw_line(
        Point::new(i32::MIN, i32::MIN),
        Point::new(i32::MAX, i32::MAX),
        Color::GREEN,
        StrokeStyle::new(1, false),
    );
    assert!(extreme.is_dirty());
    assert!(count_color(&extreme, Color::GREEN) >= 16);
}

#[test]
fn draw_rect_outline_filled_reverse_degenerate_and_offscreen() {
    // Outline with reverse drag
    let mut outline = Canvas::new(10, 10, Color::WHITE).unwrap();
    outline.draw_rect(
        Point::new(6, 5),
        Point::new(2, 1),
        Color::BLACK,
        StrokeStyle::new(1, false),
    );
    assert_eq!(outline.get_pixel(2, 1), Some(Color::BLACK));
    assert_eq!(outline.get_pixel(6, 5), Some(Color::BLACK));
    assert_eq!(outline.get_pixel(4, 3), Some(Color::WHITE));
    assert_eq!(count_color(&outline, Color::BLACK), 16);

    // Filled with reverse drag
    let mut filled = Canvas::new(10, 10, Color::WHITE).unwrap();
    filled.draw_rect(
        Point::new(6, 5),
        Point::new(2, 1),
        Color::RED,
        StrokeStyle::new(1, true),
    );
    assert_eq!(count_color(&filled, Color::RED), 25);

    // 1x1 degenerate rect
    let mut deg = Canvas::new(5, 5, Color::WHITE).unwrap();
    deg.draw_rect(
        Point::new(2, 2),
        Point::new(2, 2),
        Color::BLUE,
        StrokeStyle::new(1, false),
    );
    assert_eq!(count_color(&deg, Color::BLUE), 1);

    // Partially and fully off-screen filled rect
    let mut clipped = Canvas::new(5, 5, Color::WHITE).unwrap();
    clipped.draw_rect(
        Point::new(-10, -10),
        Point::new(-2, -2),
        Color::RED,
        StrokeStyle::new(1, true),
    );
    assert!(!clipped.is_dirty());

    clipped.draw_rect(
        Point::new(-2, -2),
        Point::new(1, 1),
        Color::GREEN,
        StrokeStyle::new(1, true),
    );
    assert_eq!(count_color(&clipped, Color::GREEN), 4);
}

#[test]
fn draw_ellipse_outline_filled_reverse_degenerate_and_huge() {
    // Odd and even outline ellipses
    let mut odd = Canvas::new(15, 15, Color::WHITE).unwrap();
    odd.draw_ellipse(
        Point::new(11, 11),
        Point::new(3, 3),
        Color::BLACK,
        StrokeStyle::new(1, false),
    );
    assert!(odd.is_dirty());
    assert_eq!(odd.get_pixel(7, 7), Some(Color::WHITE));
    assert_eq!(odd.get_pixel(7, 3), Some(Color::BLACK));
    assert_eq!(odd.get_pixel(3, 7), Some(Color::BLACK));

    let mut even = Canvas::new(12, 12, Color::WHITE).unwrap();
    even.draw_ellipse(
        Point::new(2, 2),
        Point::new(9, 7),
        Color::BLUE,
        StrokeStyle::new(1, false),
    );
    assert!(count_color(&even, Color::BLUE) > 8);
    assert_eq!(even.get_pixel(5, 4), Some(Color::WHITE));

    // Filled ellipse
    let mut filled = Canvas::new(11, 11, Color::WHITE).unwrap();
    filled.draw_ellipse(
        Point::new(8, 8),
        Point::new(2, 2),
        Color::RED,
        StrokeStyle::new(1, true),
    );
    assert_eq!(filled.get_pixel(5, 5), Some(Color::RED));
    assert_eq!(filled.get_pixel(2, 2), Some(Color::WHITE));
    assert_eq!(filled.get_pixel(8, 8), Some(Color::WHITE));
}

#[test]
fn draw_ellipse_degenerate_and_huge() {
    // 1x1 and 1xN degenerate ellipses
    let mut deg = Canvas::new(6, 6, Color::WHITE).unwrap();
    deg.draw_ellipse(
        Point::new(1, 1),
        Point::new(1, 1),
        Color::BLACK,
        StrokeStyle::new(1, true),
    );
    assert_eq!(deg.get_pixel(1, 1), Some(Color::BLACK));

    deg.draw_ellipse(
        Point::new(1, 1),
        Point::new(1, 1),
        Color::RED,
        StrokeStyle::new(1, false),
    );
    assert_eq!(deg.get_pixel(1, 1), Some(Color::RED));

    deg.draw_ellipse(
        Point::new(3, 0),
        Point::new(3, 5),
        Color::GREEN,
        StrokeStyle::new(1, false),
    );
    for y in 0..6 {
        assert_eq!(deg.get_pixel(3, y), Some(Color::GREEN));
    }

    deg.draw_ellipse(
        Point::new(0, 4),
        Point::new(5, 4),
        Color::BLUE,
        StrokeStyle::new(1, true),
    );
    for x in 0..6 {
        assert_eq!(deg.get_pixel(x, 4), Some(Color::BLUE));
    }

    // Thin tall ellipse exercises Zingl tip-completion branch
    let mut thin_tall = Canvas::new(10, 20, Color::WHITE).unwrap();
    thin_tall.draw_ellipse(
        Point::new(4, 2),
        Point::new(5, 17),
        Color::BLACK,
        StrokeStyle::new(1, false),
    );
    assert_eq!(thin_tall.get_pixel(4, 2), Some(Color::BLACK));
    assert_eq!(thin_tall.get_pixel(4, 17), Some(Color::BLACK));

    // Off-screen early exit
    let mut off = Canvas::new(8, 8, Color::WHITE).unwrap();
    off.draw_ellipse(
        Point::new(-50, -50),
        Point::new(-10, -10),
        Color::BLACK,
        StrokeStyle::new(1, false),
    );
    assert!(!off.is_dirty());

    // Huge bounding box outline & filled stay bounded and fast
    let mut huge = Canvas::new(20, 20, Color::WHITE).unwrap();
    huge.draw_ellipse(
        Point::new(-200_000, -200_000),
        Point::new(200_000, 200_000),
        Color::RED,
        StrokeStyle::new(1, true),
    );
    assert_eq!(count_color(&huge, Color::RED), 400);

    let mut huge_outline = Canvas::new(20, 20, Color::WHITE).unwrap();
    huge_outline.draw_ellipse(
        Point::new(-200_000, 5),
        Point::new(200_000, 200_005),
        Color::BLACK,
        StrokeStyle::new(1, false),
    );
    assert!(huge_outline.is_dirty());
    assert!(count_color(&huge_outline, Color::BLACK) > 0);

    let mut huge_side = Canvas::new(20, 20, Color::WHITE).unwrap();
    huge_side.draw_ellipse(
        Point::new(5, -200_000),
        Point::new(200_005, 200_000),
        Color::BLUE,
        StrokeStyle::new(1, false),
    );
    assert!(huge_side.is_dirty());
    assert!(count_color(&huge_side, Color::BLUE) > 0);

    let mut huge_corner = Canvas::new(20, 20, Color::WHITE).unwrap();
    huge_corner.draw_ellipse(
        Point::new(-200_000, 0),
        Point::new(10, 200_000),
        Color::BLACK,
        StrokeStyle::new(1, false),
    );
    assert!(!huge_corner.is_dirty());
}

#[test]
fn flood_fill_enclosed_large_canvas_and_noops() {
    // Enclosed rectangle boundary keeps exterior untouched
    let mut canvas = Canvas::new(10, 10, Color::WHITE).unwrap();
    canvas.draw_rect(
        Point::new(2, 2),
        Point::new(7, 7),
        Color::BLACK,
        StrokeStyle::new(1, false),
    );
    canvas.mark_clean();

    // Out-of-bounds returns false without setting dirty
    assert!(!canvas.flood_fill(Point::new(-1, 0), Color::RED));
    assert!(!canvas.is_dirty());

    // Target == replacement returns false without setting dirty
    assert!(!canvas.flood_fill(Point::new(4, 4), Color::WHITE));
    assert!(!canvas.is_dirty());

    // Fill interior
    assert!(canvas.flood_fill(Point::new(4, 4), Color::RED));
    assert!(canvas.is_dirty());
    assert_eq!(count_color(&canvas, Color::RED), 16);
    assert_eq!(canvas.get_pixel(0, 0), Some(Color::WHITE));
    assert_eq!(canvas.get_pixel(2, 2), Some(Color::BLACK));

    // Concave U-shaped barrier tests multi-span backtracking
    let mut u_shape = Canvas::new(9, 9, Color::WHITE).unwrap();
    for x in 2..=6 {
        u_shape.set_pixel(x, 2, Color::BLACK);
        u_shape.set_pixel(x, 6, Color::BLACK);
    }
    for y in 2..=6 {
        u_shape.set_pixel(2, y, Color::BLACK);
    }
    assert!(u_shape.flood_fill(Point::new(0, 0), Color::YELLOW));
    assert_eq!(u_shape.get_pixel(4, 4), Some(Color::YELLOW));
    assert_eq!(u_shape.get_pixel(8, 8), Some(Color::YELLOW));

    // Large 256x256 full-canvas fill without stack overflow
    let mut large = Canvas::new(256, 256, Color::WHITE).unwrap();
    assert!(large.flood_fill(Point::new(128, 128), Color::CYAN));
    assert_eq!(count_color(&large, Color::CYAN), 256 * 256);
}

#[test]
fn flood_fill_checkerboard_and_comb_stay_bounded_and_exact() {
    // Checkerboard: only origin matches as a 4-connected component
    let mut checker = Canvas::new(64, 64, Color::WHITE).unwrap();
    for y in 0..64 {
        for x in 0..64 {
            if (x + y) % 2 == 1 {
                checker.set_pixel(x, y, Color::BLACK);
            }
        }
    }
    assert!(checker.flood_fill(Point::new(0, 0), Color::RED));
    assert_eq!(count_color(&checker, Color::RED), 1);
    assert_eq!(checker.get_pixel(1, 0), Some(Color::BLACK));
    assert_eq!(checker.get_pixel(2, 0), Some(Color::WHITE));

    // 512x512 alternating solid/perforated comb overflows MAX_FLOOD_FILL_STACK (16,384)
    // and exercises SeedBitset deduplication and batch draining.
    let mut comb = Canvas::new(512, 512, Color::WHITE).unwrap();
    for y in 0..512 {
        for x in 0..512 {
            if y % 2 == 1 && x % 2 == 1 {
                comb.set_pixel(x, y, Color::BLACK);
            }
        }
    }
    // Carve an isolated white pocket in the bottom-right corner adjacent to a
    // pre-existing replacement-colored (RED) pixel to ensure no leaking occurs.
    for x in 508..512 {
        comb.set_pixel(x, 508, Color::BLACK);
    }
    for y in 508..512 {
        comb.set_pixel(508, y, Color::BLACK);
    }
    comb.set_pixel(510, 510, Color::RED);
    comb.set_pixel(511, 510, Color::WHITE);
    comb.set_pixel(510, 511, Color::WHITE);
    comb.set_pixel(511, 511, Color::WHITE);
    let mut expected_filled = 0;
    for y in 0..512 {
        for x in 0..512 {
            if (x >= 508 && y >= 508) || comb.get_pixel(x, y) == Some(Color::BLACK) {
                continue;
            }
            expected_filled += 1;
        }
    }

    assert!(comb.flood_fill(Point::new(0, 0), Color::RED));
    // Pre-existing RED pixel in the isolated pocket is +1; interior white stays untouched.
    assert_eq!(count_color(&comb, Color::RED), expected_filled + 1);
    assert_eq!(comb.get_pixel(511, 511), Some(Color::WHITE));
    assert_eq!(comb.get_pixel(510, 511), Some(Color::WHITE));
    assert_eq!(comb.get_pixel(511, 510), Some(Color::WHITE));
    assert_eq!(comb.get_pixel(1, 1), Some(Color::BLACK));
}

#[test]
fn seed_bitset_handles_bounds_and_deduplication() {
    use super::{MAX_FLOOD_FILL_STACK, SeedBitset};

    let mut bs = SeedBitset::new(8, 4);
    let mut out = Vec::new();
    bs.drain_into(&mut out, |_, _| true);
    assert_eq!(out, [] as [(i32, i32); 0]);

    bs.set(-1, 0);
    bs.set(0, -1);
    bs.set(8, 0);
    bs.set(0, 4);
    assert_eq!(bs.active_words, [] as [usize; 0]);

    bs.set(3, 2);
    bs.set(3, 2);
    bs.set(7, 3);
    assert_eq!(bs.active_words.len(), 1);

    // Pre-populate stack to MAX_FLOOD_FILL_STACK - 1 to exercise partial word drain.
    out.resize(MAX_FLOOD_FILL_STACK - 1, (0, 0));
    bs.drain_into(&mut out, |_, _| true);
    assert_eq!(out.len(), MAX_FLOOD_FILL_STACK);
    assert_eq!(out.last().copied(), Some((3, 2)));
    assert_eq!(bs.active_words.len(), 1);

    out.clear();
    bs.drain_into(&mut out, |_, _| true);
    assert_eq!(out, vec![(7, 3)]);
    assert_eq!(bs.active_words, [] as [usize; 0]);
}

#[test]
fn flood_fill_sparse_overflow_comb_and_stem_completes_exact() {
    // 512x512 alternating solid/perforated comb in the top of a 520x1024 canvas,
    // connected downward at x=510 and across the bottom to an upward stem at x=513.
    let mut canvas = Canvas::new(520, 1024, Color::BLACK).unwrap();
    let mut expected = 0;
    for y in 0..512 {
        for x in 0..512 {
            if !(y % 2 == 1 && x % 2 == 1) {
                canvas.set_pixel(x, y, Color::WHITE);
                expected += 1;
            }
        }
    }
    // Downward connector from bottom of comb at x=510.
    for y in 512..=1020 {
        canvas.set_pixel(510, y, Color::WHITE);
        expected += 1;
    }
    // Bottom bridge from x=510 to x=513.
    for x in 511..=513 {
        canvas.set_pixel(x, 1020, Color::WHITE);
        expected += 1;
    }
    // Upward stem at x=513 (sparse continuation across otherwise empty rows).
    for y in 0..1020 {
        canvas.set_pixel(513, y, Color::WHITE);
        expected += 1;
    }

    assert!(canvas.flood_fill(Point::new(0, 0), Color::CYAN));
    assert_eq!(count_color(&canvas, Color::CYAN), expected);
    assert_eq!(canvas.get_pixel(513, 0), Some(Color::CYAN));
    assert_eq!(canvas.get_pixel(512, 0), Some(Color::BLACK));
    assert_eq!(canvas.get_pixel(1, 1), Some(Color::BLACK));
}

#[test]
fn pick_color_and_preview_helpers_do_not_mutate() {
    let mut canvas = Canvas::new(8, 8, Color::WHITE).unwrap();
    canvas.set_pixel(3, 4, Color::MAGENTA);
    canvas.mark_clean();

    assert_eq!(canvas.pick_color(Point::new(3, 4)), Some(Color::MAGENTA));
    assert_eq!(canvas.pick_color(Point::new(8, 0)), None);

    let preview_line = canvas.preview_shape(
        Tool::Line,
        Point::new(0, 0),
        Point::new(7, 7),
        Color::BLACK,
        StrokeStyle::new(1, false),
    );
    assert!(!canvas.is_dirty());
    assert_eq!(canvas.get_pixel(0, 0), Some(Color::WHITE));
    assert_eq!(preview_line.get_pixel(0, 0), Some(Color::BLACK));
    assert_eq!(preview_line.get_pixel(7, 7), Some(Color::BLACK));

    let preview_ellipse = canvas.preview_shape(
        Tool::Ellipse,
        Point::new(1, 1),
        Point::new(6, 6),
        Color::BLUE,
        StrokeStyle::new(1, true),
    );
    assert_eq!(preview_ellipse.get_pixel(3, 3), Some(Color::BLUE));
    assert!(!canvas.is_dirty());

    let mut buf = Vec::new();
    canvas.copy_rgba_with_preview(
        &mut buf,
        Tool::Rect,
        Point::new(1, 1),
        Point::new(3, 3),
        Color::RED,
        StrokeStyle::new(1, true),
    );
    assert!(!canvas.is_dirty());
    let preview_canvas = Canvas::from_rgba(8, 8, buf.clone()).unwrap();
    assert_eq!(preview_canvas.get_pixel(2, 2), Some(Color::RED));
    assert_eq!(canvas.get_pixel(2, 2), Some(Color::WHITE));

    canvas.copy_rgba_with_preview(
        &mut buf,
        Tool::Ellipse,
        Point::new(1, 1),
        Point::new(5, 5),
        Color::GREEN,
        StrokeStyle::new(1, false),
    );
    let ellipse_canvas = Canvas::from_rgba(8, 8, buf.clone()).unwrap();
    assert_eq!(ellipse_canvas.get_pixel(3, 1), Some(Color::GREEN));

    // Non-shape tools leave buffer identical to canvas
    for tool in [
        Tool::Pencil,
        Tool::Eraser,
        Tool::Fill,
        Tool::Eyedropper,
        Tool::Text,
    ] {
        canvas.copy_rgba_with_preview(
            &mut buf,
            tool,
            Point::new(0, 0),
            Point::new(7, 7),
            Color::BLACK,
            StrokeStyle::new(1, false),
        );
        assert_eq!(buf.as_slice(), canvas.as_rgba());
    }

    let plain_clone = canvas.preview_shape(
        Tool::Fill,
        Point::new(0, 0),
        Point::new(7, 7),
        Color::BLACK,
        StrokeStyle::new(1, false),
    );
    assert_eq!(plain_clone.as_rgba(), canvas.as_rgba());
}

#[test]
fn stroke_reaches_canvas_matches_exact_circular_stamp_geometry() {
    let mut canvas = Canvas::new(16, 16, Color::WHITE).unwrap();
    let big = StrokeStyle::new(20, false);

    // Size-20 bounding box at (-8, -8) covers (-17..=2, -17..=2), clipping (0, 0),
    // yet the circular stamp paints no pixel on the canvas.
    assert!(!canvas.stroke_reaches_canvas(Point::new(-8, -8), Point::new(-8, -8), big));
    canvas.draw_brush_stamp(Point::new(-8, -8), Color::BLACK, 20);
    assert!(!canvas.is_dirty());

    // One pixel closer at (-7, -7) reaches (0, 0).
    assert!(canvas.stroke_reaches_canvas(Point::new(-7, -7), Point::new(-7, -7), big));
    canvas.draw_brush_stamp(Point::new(-7, -7), Color::BLACK, 20);
    assert!(canvas.is_dirty());
    assert_eq!(canvas.get_pixel(0, 0), Some(Color::BLACK));

    // Exhaustive parity across odd and even sizes near all four corners.
    for size in [1_u16, 2, 3, 4, 7, 8, 15, 16, 20] {
        let style = StrokeStyle::new(size, false);
        let r = i32::from(size);
        for (bx, by) in [(-r, -r), (15, -r), (-r, 15), (15, 15)] {
            for dy in 0..=r + 1 {
                for dx in 0..=r + 1 {
                    let p = Point::new(bx + dx, by + dy);
                    let mut stamp_canvas = Canvas::new(16, 16, Color::WHITE).unwrap();
                    stamp_canvas.draw_brush_stamp(p, Color::BLACK, size);
                    assert_eq!(
                        stamp_canvas.stroke_reaches_canvas(p, p, style),
                        stamp_canvas.is_dirty(),
                        "stamp parity size={size} p={p:?}"
                    );
                }
            }
        }
        // Diagonal segments skirting corners plus extreme coordinates.
        for (from, to) in [
            (Point::new(-r, 0), Point::new(0, -r)),
            (Point::new(15, -r), Point::new(15 + r, 0)),
            (Point::new(-r, 15), Point::new(0, 15 + r)),
            (
                Point::new(i32::MIN, i32::MIN),
                Point::new(i32::MIN + 50, i32::MIN),
            ),
            (
                Point::new(i32::MAX - 50, i32::MAX),
                Point::new(i32::MAX, i32::MAX),
            ),
        ] {
            let mut line_canvas = Canvas::new(16, 16, Color::WHITE).unwrap();
            line_canvas.draw_line(from, to, Color::BLACK, style);
            assert_eq!(
                line_canvas.stroke_reaches_canvas(from, to, style),
                line_canvas.is_dirty(),
                "line parity size={size} from={from:?} to={to:?}"
            );
        }
    }

    // Near-edge segments: verify true phase-preserving `draw_line` matches `stroke_reaches_canvas`.
    // `(-13, 0) -> (10, -2)` and `(41, -1) -> (-40, -6)` miss the canvas on true unclipped Bresenham
    // (old Liang-Barsky restart had distorted their phase onto the top edge).
    for (w, h, size, from, to, expect_dirty) in [
        (16, 16, 1_u16, Point::new(-13, 0), Point::new(10, -2), false),
        (
            23,
            19,
            3_u16,
            Point::new(41, -1),
            Point::new(-40, -6),
            false,
        ),
        (16, 16, 1_u16, Point::new(-11, 0), Point::new(12, -1), true),
        (23, 19, 3_u16, Point::new(41, -1), Point::new(-40, -2), true),
    ] {
        let style = StrokeStyle::new(size, false);
        let mut line_canvas = Canvas::new(w, h, Color::WHITE).unwrap();
        line_canvas.draw_line(from, to, Color::BLACK, style);
        assert_eq!(
            line_canvas.is_dirty(),
            expect_dirty,
            "unexpected dirty state on {w}x{h} size={size} {from:?}->{to:?}"
        );
        assert_eq!(
            line_canvas.stroke_reaches_canvas(from, to, style),
            expect_dirty,
            "expected stroke_reaches_canvas parity on {w}x{h} size={size} {from:?}->{to:?}"
        );
    }
}

#[test]
fn brush_tip_wire_roundtrip_and_invalid_values() {
    assert_eq!(BrushTip::default(), BrushTip::Round);
    assert_eq!(
        BrushTip::ALL,
        [
            BrushTip::Round,
            BrushTip::Square,
            BrushTip::Pixel1px,
            BrushTip::Diamond,
            BrushTip::Dither,
        ]
    );
    let expected = ["round", "square", "pixel_1px", "diamond", "dither"];
    for (tip, wire) in BrushTip::ALL.into_iter().zip(expected) {
        assert_eq!(tip.as_str(), wire);
        assert_eq!(BrushTip::from_wire(wire), Some(tip));
    }
    for bad in ["", "ROUND", "star", "pixel1px", "circle"] {
        assert_eq!(BrushTip::from_wire(bad), None);
    }
}

#[test]
fn brush_tip_stamp_geometry_and_helper_match_canvas() {
    // Exact shapes at size 5 on center (7, 7)
    let mut square = Canvas::new(15, 15, Color::WHITE).unwrap();
    let sq_style = StrokeStyle::new(5, false).with_tip(BrushTip::Square);
    square.draw_brush_stamp_styled(Point::new(7, 7), Color::BLACK, sq_style);
    assert_eq!(count_color(&square, Color::BLACK), 25);

    let mut pixel = Canvas::new(15, 15, Color::WHITE).unwrap();
    let px_style = StrokeStyle::new(9, false).with_tip(BrushTip::Pixel1px);
    assert_eq!(px_style.size, 9);
    assert_eq!(px_style.effective_stamp_size(), 1);
    pixel.draw_brush_stamp_styled(Point::new(7, 7), Color::BLACK, px_style);
    assert_eq!(count_color(&pixel, Color::BLACK), 1);
    assert_eq!(pixel.get_pixel(7, 7), Some(Color::BLACK));

    let mut diamond = Canvas::new(15, 15, Color::WHITE).unwrap();
    let dm_style = StrokeStyle::new(5, false).with_tip(BrushTip::Diamond);
    diamond.draw_brush_stamp_styled(Point::new(7, 7), Color::BLACK, dm_style);
    // Manhattan radius 2 has 1 + 4 + 8 = 13 pixels
    assert_eq!(count_color(&diamond, Color::BLACK), 13);
    assert_eq!(diamond.get_pixel(5, 7), Some(Color::BLACK));
    assert_eq!(diamond.get_pixel(6, 6), Some(Color::BLACK));
    assert_eq!(diamond.get_pixel(5, 6), Some(Color::WHITE));

    // Helper parity across all 5 tips and diameters 1..=9 (odd and even)
    for tip in BrushTip::ALL {
        for size in 1_u16..=9 {
            let style = StrokeStyle::new(size, false).with_tip(tip);
            let center = Point::new(10, 10);
            let mut from_canvas = Canvas::new(24, 24, Color::WHITE).unwrap();
            from_canvas.draw_brush_stamp_styled(center, Color::BLACK, style);

            let mut from_helper = Canvas::new(24, 24, Color::WHITE).unwrap();
            for_each_brush_stamp_pixel(center, style, |pt| {
                let _ = from_helper.set_pixel(pt.x, pt.y, Color::BLACK);
            });
            assert_eq!(
                from_canvas.as_rgba(),
                from_helper.as_rgba(),
                "helper mismatch tip={tip:?} size={size}"
            );
        }
    }

    // Extreme coordinate wrap check does not panic
    let mut wrapped = Vec::new();
    for_each_brush_stamp_pixel(
        Point::new(i32::MAX, i32::MIN),
        StrokeStyle::new(3, false).with_tip(BrushTip::Dither),
        |pt| wrapped.push(pt),
    );
    assert_ne!(wrapped, [] as [crate::canvas::Point; 0]);
}

#[test]
fn dither_checkerboard_stays_world_aligned_across_strokes() {
    let mut canvas = Canvas::new(32, 32, Color::WHITE).unwrap();
    let style = StrokeStyle::new(7, false).with_tip(BrushTip::Dither);
    canvas.draw_line(Point::new(4, 4), Point::new(24, 18), Color::BLACK, style);
    canvas.draw_line(Point::new(24, 18), Point::new(8, 25), Color::BLACK, style);

    let mut painted = 0_usize;
    for y in 0..32_i32 {
        for x in 0..32_i32 {
            let is_black = canvas.get_pixel(x, y) == Some(Color::BLACK);
            if is_black {
                assert_eq!((x ^ y) & 1, 0, "dither painted odd-parity pixel ({x}, {y})");
                painted += 1;
            }
        }
    }
    assert!(painted > 20);

    // Size-1 Dither line obeys world-aligned checkerboard parity too.
    let mut d1_line = Canvas::new(8, 4, Color::WHITE).unwrap();
    let d1_style = StrokeStyle::new(1, false).with_tip(BrushTip::Dither);
    d1_line.draw_line(Point::new(0, 0), Point::new(3, 0), Color::BLACK, d1_style);
    assert_eq!(d1_line.get_pixel(0, 0), Some(Color::BLACK));
    assert_eq!(d1_line.get_pixel(1, 0), Some(Color::WHITE));
    assert_eq!(d1_line.get_pixel(2, 0), Some(Color::BLACK));
    assert_eq!(d1_line.get_pixel(3, 0), Some(Color::WHITE));
    assert_eq!(count_color(&d1_line, Color::BLACK), 2);
    assert!(d1_line.stroke_reaches_canvas(Point::new(0, 0), Point::new(3, 0), d1_style));

    // Isolated odd-parity size-1 Dither stamp paints zero pixels and reports unreachable.
    let mut d1_odd = Canvas::new(8, 8, Color::WHITE).unwrap();
    let odd_pt = Point::new(1, 0);
    assert!(!d1_odd.stroke_reaches_canvas(odd_pt, odd_pt, d1_style));
    d1_odd.draw_brush_stamp_styled(odd_pt, Color::BLACK, d1_style);
    assert!(!d1_odd.is_dirty());
    assert_eq!(count_color(&d1_odd, Color::BLACK), 0);
}

#[test]
fn rect_and_ellipse_outlines_stay_circular_with_non_round_tip() {
    let round_style = StrokeStyle::new(5, false).with_tip(BrushTip::Round);
    let square_style = StrokeStyle::new(5, false).with_tip(BrushTip::Square);
    let dither_style = StrokeStyle::new(5, false).with_tip(BrushTip::Dither);

    for shape in ["rect", "ellipse"] {
        let mut base = Canvas::new(32, 32, Color::WHITE).unwrap();
        let mut with_sq = Canvas::new(32, 32, Color::WHITE).unwrap();
        let mut with_dth = Canvas::new(32, 32, Color::WHITE).unwrap();
        if shape == "rect" {
            base.draw_rect(
                Point::new(6, 6),
                Point::new(25, 25),
                Color::BLACK,
                round_style,
            );
            with_sq.draw_rect(
                Point::new(6, 6),
                Point::new(25, 25),
                Color::BLACK,
                square_style,
            );
            with_dth.draw_rect(
                Point::new(6, 6),
                Point::new(25, 25),
                Color::BLACK,
                dither_style,
            );
        } else {
            base.draw_ellipse(
                Point::new(6, 6),
                Point::new(25, 25),
                Color::BLACK,
                round_style,
            );
            with_sq.draw_ellipse(
                Point::new(6, 6),
                Point::new(25, 25),
                Color::BLACK,
                square_style,
            );
            with_dth.draw_ellipse(
                Point::new(6, 6),
                Point::new(25, 25),
                Color::BLACK,
                dither_style,
            );
        }
        assert_eq!(base.as_rgba(), with_sq.as_rgba(), "{shape} square mismatch");
        assert_eq!(
            base.as_rgba(),
            with_dth.as_rgba(),
            "{shape} dither mismatch"
        );
    }

    // Degenerate 1xN ellipse outline also remains circular
    let mut e_base = Canvas::new(16, 16, Color::WHITE).unwrap();
    let mut e_sq = Canvas::new(16, 16, Color::WHITE).unwrap();
    e_base.draw_ellipse(
        Point::new(8, 2),
        Point::new(8, 13),
        Color::BLACK,
        round_style,
    );
    e_sq.draw_ellipse(
        Point::new(8, 2),
        Point::new(8, 13),
        Color::BLACK,
        square_style,
    );
    assert_eq!(e_base.as_rgba(), e_sq.as_rgba());
}

#[test]
fn stroke_reaches_canvas_exact_parity_all_tips() {
    for tip in BrushTip::ALL {
        for size in 1_u16..=9 {
            let style = StrokeStyle::new(size, false).with_tip(tip);
            let r = i32::from(style.effective_stamp_size());
            // Exhaustive corner checks on 12x12 canvas
            for (bx, by) in [(-r, -r), (11, -r), (-r, 11), (11, 11)] {
                for dy in 0..=r + 1 {
                    for dx in 0..=r + 1 {
                        let p = Point::new(bx + dx, by + dy);
                        let mut c = Canvas::new(12, 12, Color::WHITE).unwrap();
                        c.draw_brush_stamp_styled(p, Color::BLACK, style);
                        assert_eq!(
                            c.stroke_reaches_canvas(p, p, style),
                            c.is_dirty(),
                            "parity failed tip={tip:?} size={size} p={p:?}"
                        );
                    }
                }
            }
            // Diagonal segments skirting corners and 1x1 canvas edges
            for (from, to) in [
                (Point::new(-r, 0), Point::new(0, -r)),
                (Point::new(11, -r), Point::new(11 + r, 0)),
                (Point::new(-r, 11), Point::new(0, 11 + r)),
                (Point::new(-r - 1, -1), Point::new(13, -1)),
            ] {
                let mut c = Canvas::new(12, 12, Color::WHITE).unwrap();
                c.draw_line(from, to, Color::BLACK, style);
                assert_eq!(
                    c.stroke_reaches_canvas(from, to, style),
                    c.is_dirty(),
                    "line parity failed tip={tip:?} size={size} from={from:?} to={to:?}"
                );
            }
            // 1x1 canvas corner check (critical for odd-parity center Dither stamps)
            for dy in -r..=r {
                for dx in -r..=r {
                    let p = Point::new(dx, dy);
                    let mut c = Canvas::new(1, 1, Color::WHITE).unwrap();
                    c.draw_brush_stamp_styled(p, Color::BLACK, style);
                    assert_eq!(
                        c.stroke_reaches_canvas(p, p, style),
                        c.is_dirty(),
                        "1x1 parity failed tip={tip:?} size={size} p={p:?}"
                    );
                }
            }
        }
    }
}

fn unclipped_bresenham_in_box(
    from: Point,
    to: Point,
    min_x: i64,
    max_x: i64,
    min_y: i64,
    max_y: i64,
) -> Vec<Point> {
    let mut x = i64::from(from.x);
    let mut y = i64::from(from.y);
    let x1 = i64::from(to.x);
    let y1 = i64::from(to.y);
    let adx = (x1 - x).abs();
    let ady = -(y1 - y).abs();
    let sx = if x < x1 { 1 } else { -1 };
    let sy = if y < y1 { 1 } else { -1 };
    let mut err = adx + ady;
    let mut out = Vec::new();
    loop {
        if min_x <= x && x <= max_x && min_y <= y && y <= max_y {
            out.push(Point::new(
                i32::try_from(x).unwrap(),
                i32::try_from(y).unwrap(),
            ));
        }
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= ady {
            err += ady;
            x += sx;
        }
        if e2 <= adx {
            err += adx;
            y += sy;
        }
    }
    out
}

#[test]
fn bresenham_clip_preserves_phase_and_matches_unclipped_reference() {
    // Regression: size-1 Dither line `(-5, 0) -> (2, 5)` on 8x8 hits even-parity `(0, 4)`.
    let mut visited = Vec::new();
    let _ = for_each_line_point(8, 8, Point::new(-5, 0), Point::new(2, 5), 1, |pt| {
        visited.push(pt);
        ControlFlow::Continue(())
    });
    assert!(
        visited.contains(&Point::new(0, 4)),
        "expected clipped line to preserve (0, 4), got {visited:?}"
    );
    let d1 = StrokeStyle::new(1, false).with_tip(BrushTip::Dither);
    let mut canvas = Canvas::new(8, 8, Color::WHITE).unwrap();
    assert!(canvas.stroke_reaches_canvas(Point::new(-5, 0), Point::new(2, 5), d1));
    canvas.draw_line(Point::new(-5, 0), Point::new(2, 5), Color::BLACK, d1);
    assert_eq!(canvas.get_pixel(0, 4), Some(Color::BLACK));

    // Brute-force equivalence across octants, slopes, ties, axes, single points, and negative starts.
    let (w, h, size) = (8_u32, 7_u32, 2_u16);
    let pad = i64::from(size) + 2;
    let (min_x, max_x) = (-pad, i64::from(w) - 1 + pad);
    let (min_y, max_y) = (-pad, i64::from(h) - 1 + pad);
    let cases = [
        (Point::new(-5, 0), Point::new(2, 5)),
        (Point::new(2, 5), Point::new(-5, 0)),
        (Point::new(-9, -6), Point::new(14, 11)),
        (Point::new(14, -6), Point::new(-9, 11)),
        (Point::new(-7, 13), Point::new(10, -8)),
        (Point::new(-6, -6), Point::new(12, 12)), // exact diagonal tie
        (Point::new(12, 12), Point::new(-6, -6)),
        (Point::new(-3, 2), Point::new(15, 2)),   // horizontal
        (Point::new(3, -9), Point::new(3, 15)),   // vertical
        (Point::new(4, 3), Point::new(4, 3)),     // single point inside
        (Point::new(-20, 3), Point::new(-20, 3)), // single point outside
        (Point::new(-12, -10), Point::new(-8, 20)), // clipped past corner
        (Point::new(-4, -3), Point::new(11, 18)), // steep slope (ady > adx)
        (Point::new(11, 18), Point::new(-4, -3)),
    ];
    for (from, to) in cases {
        let expected = unclipped_bresenham_in_box(from, to, min_x, max_x, min_y, max_y);
        let mut actual = Vec::new();
        let _ = for_each_line_point(w, h, from, to, size, |pt| {
            actual.push(pt);
            ControlFlow::Continue(())
        });
        assert_eq!(actual, expected, "phase mismatch from={from:?} to={to:?}");
    }

    // Extreme i32::MIN..=i32::MAX endpoints remain bounded and non-empty.
    let mut extreme_count = 0_usize;
    let _ = for_each_line_point(
        16,
        16,
        Point::new(i32::MIN, i32::MIN),
        Point::new(i32::MAX, i32::MAX),
        1,
        |_| {
            extreme_count += 1;
            ControlFlow::Continue(())
        },
    );
    assert!(extreme_count > 0 && extreme_count <= 32);
}
