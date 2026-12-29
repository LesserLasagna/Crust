//! Pure-Rust pixel-art bitmap icons rendered on `egui::Painter` pixel grids.

use crust_core::{BrushTip, Tool};
use eframe::egui;

use crate::theme;

pub(super) const BASE_CELL_POINTS: f32 = 2.0;

const SELECT_BMP: [&str; 10] = [
    "##.##.##..",
    "#........#",
    "#........#",
    "..........",
    "#........#",
    "#........#",
    "..........",
    "#........#",
    "#........#",
    "##.##.##..",
];
const PENCIL_BMP: [&str; 10] = [
    ".......##.",
    "......####",
    ".....####.",
    "....####..",
    "...####...",
    "..####....",
    ".####.....",
    ".###......",
    "##........",
    "#.........",
];
const ERASER_BMP: [&str; 10] = [
    "....#####.",
    "...######.",
    "..######..",
    ".######...",
    "######....",
    "#....#....",
    "#....#....",
    "#####.....",
    "..........",
    "..........",
];
const FILL_BMP: [&str; 10] = [
    "....##....",
    "...#..#...",
    "..#....#..",
    ".########.",
    "##########",
    "#########.",
    "########..",
    ".######..#",
    "..####..##",
    "........##",
];
const LINE_BMP: [&str; 10] = [
    "........##",
    ".......##.",
    "......##..",
    ".....##...",
    "....##....",
    "...##.....",
    "..##......",
    ".##.......",
    "##........",
    "..........",
];
const RECT_BMP: [&str; 10] = [
    "##########",
    "#........#",
    "#........#",
    "#........#",
    "#........#",
    "#........#",
    "#........#",
    "#........#",
    "##########",
    "..........",
];
const ELLIPSE_BMP: [&str; 10] = [
    "...####...",
    ".##....##.",
    "#........#",
    "#........#",
    "#........#",
    "#........#",
    ".##....##.",
    "...####...",
    "..........",
    "..........",
];
const EYEDROPPER_BMP: [&str; 10] = [
    ".......##.",
    "......####",
    ".....#####",
    "....#####.",
    "...####...",
    "..##.#....",
    ".##.......",
    "#.#.......",
    "##........",
    "..........",
];
const TEXT_BMP: [&str; 10] = [
    "#########.",
    "#...#...#.",
    "....#.....",
    "....#.....",
    "....#.....",
    "....#.....",
    "....#.....",
    "....#.....",
    "...###....",
    "..........",
];

/// Returns a 10x10 bitmap (`'#'` = pixel on, `'.'` = off) for each drawing tool.
#[must_use]
pub(super) const fn tool_bitmap(tool: Tool) -> [&'static str; 10] {
    match tool {
        Tool::Select => SELECT_BMP,
        Tool::Pencil => PENCIL_BMP,
        Tool::Eraser => ERASER_BMP,
        Tool::Fill => FILL_BMP,
        Tool::Line => LINE_BMP,
        Tool::Rect => RECT_BMP,
        Tool::Ellipse => ELLIPSE_BMP,
        Tool::Eyedropper => EYEDROPPER_BMP,
        Tool::Text => TEXT_BMP,
    }
}

const BRUSH_DOT_1: [&str; 10] = [
    "..........",
    "..........",
    "..........",
    "..........",
    "....##....",
    "....##....",
    "..........",
    "..........",
    "..........",
    "..........",
];
const BRUSH_DOT_2: [&str; 10] = [
    "..........",
    "..........",
    "..........",
    "....##....",
    "...####...",
    "...####...",
    "....##....",
    "..........",
    "..........",
    "..........",
];
const BRUSH_DOT_4: [&str; 10] = [
    "..........",
    "..........",
    "..........",
    "...####...",
    "...####...",
    "...####...",
    "...####...",
    "..........",
    "..........",
    "..........",
];
const BRUSH_DOT_8: [&str; 10] = [
    "..........",
    "..........",
    "...####...",
    "..######..",
    "..######..",
    "..######..",
    "..######..",
    "...####...",
    "..........",
    "..........",
];
const BRUSH_DOT_16: [&str; 10] = [
    "..........",
    "...####...",
    "..######..",
    ".########.",
    ".########.",
    ".########.",
    ".########.",
    "..######..",
    "...####...",
    "..........",
];
const BRUSH_DOT_32: [&str; 10] = [
    "..######..",
    ".########.",
    "##########",
    "##########",
    "##########",
    "##########",
    "##########",
    "##########",
    ".########.",
    "..######..",
];

/// Returns a symmetric 10x10 pixel-dot bitmap for brush diameter presets `[1, 2, 4, 8, 16, 32]`.
#[must_use]
pub(super) const fn brush_dot_bitmap(preset: u16) -> [&'static str; 10] {
    match preset {
        2 => BRUSH_DOT_2,
        4 => BRUSH_DOT_4,
        8 => BRUSH_DOT_8,
        16 => BRUSH_DOT_16,
        32 => BRUSH_DOT_32,
        _ => BRUSH_DOT_1,
    }
}

const BRUSH_TIP_ROUND: [&str; 10] = [
    "...####...",
    "..######..",
    ".########.",
    "##########",
    "##########",
    "##########",
    "##########",
    ".########.",
    "..######..",
    "...####...",
];
const BRUSH_TIP_SQUARE: [&str; 10] = [
    "..........",
    ".########.",
    ".########.",
    ".########.",
    ".########.",
    ".########.",
    ".########.",
    ".########.",
    ".########.",
    "..........",
];
const BRUSH_TIP_PIXEL_1PX: [&str; 10] = [
    "....##....",
    "....##....",
    "..........",
    "..........",
    "##..##..##",
    "##..##..##",
    "..........",
    "..........",
    "....##....",
    "....##....",
];
const BRUSH_TIP_DIAMOND: [&str; 10] = [
    "....##....",
    "...####...",
    "..######..",
    ".########.",
    "##########",
    "##########",
    ".########.",
    "..######..",
    "...####...",
    "....##....",
];
const fn mask_dither_byte(byte: u8, x: usize, y: usize) -> u8 {
    if byte == b'#' && ((x ^ y) & 1) == 1 {
        b'#'
    } else {
        b'.'
    }
}

const fn dither_row_bytes(row: &str, y: usize) -> [u8; 10] {
    match row.as_bytes() {
        &[b0, b1, b2, b3, b4, b5, b6, b7, b8, b9] => [
            mask_dither_byte(b0, 0, y),
            mask_dither_byte(b1, 1, y),
            mask_dither_byte(b2, 2, y),
            mask_dither_byte(b3, 3, y),
            mask_dither_byte(b4, 4, y),
            mask_dither_byte(b5, 5, y),
            mask_dither_byte(b6, 6, y),
            mask_dither_byte(b7, 7, y),
            mask_dither_byte(b8, 8, y),
            mask_dither_byte(b9, 9, y),
        ],
        _ => [b'.'; 10],
    }
}

const fn dither_bytes_to_str(bytes: &'static [u8; 10]) -> &'static str {
    match std::str::from_utf8(bytes) {
        Ok(row) => row,
        Err(_) => "",
    }
}

const BRUSH_TIP_DITHER_BYTES: [[u8; 10]; 10] = {
    let [r0, r1, r2, r3, r4, r5, r6, r7, r8, r9] = BRUSH_TIP_ROUND;
    [
        dither_row_bytes(r0, 0),
        dither_row_bytes(r1, 1),
        dither_row_bytes(r2, 2),
        dither_row_bytes(r3, 3),
        dither_row_bytes(r4, 4),
        dither_row_bytes(r5, 5),
        dither_row_bytes(r6, 6),
        dither_row_bytes(r7, 7),
        dither_row_bytes(r8, 8),
        dither_row_bytes(r9, 9),
    ]
};

const BRUSH_TIP_DITHER: [&str; 10] = {
    let [b0, b1, b2, b3, b4, b5, b6, b7, b8, b9] = &BRUSH_TIP_DITHER_BYTES;
    [
        dither_bytes_to_str(b0),
        dither_bytes_to_str(b1),
        dither_bytes_to_str(b2),
        dither_bytes_to_str(b3),
        dither_bytes_to_str(b4),
        dither_bytes_to_str(b5),
        dither_bytes_to_str(b6),
        dither_bytes_to_str(b7),
        dither_bytes_to_str(b8),
        dither_bytes_to_str(b9),
    ]
};

/// Returns a 10x10 pixel bitmap (`'#'` = pixel on, `'.'` = off) for each [`BrushTip`].
#[must_use]
pub(super) const fn brush_tip_bitmap(tip: BrushTip) -> [&'static str; 10] {
    match tip {
        BrushTip::Round => BRUSH_TIP_ROUND,
        BrushTip::Square => BRUSH_TIP_SQUARE,
        BrushTip::Pixel1px => BRUSH_TIP_PIXEL_1PX,
        BrushTip::Diamond => BRUSH_TIP_DIAMOND,
        BrushTip::Dither => BRUSH_TIP_DITHER,
    }
}

/// Returns the human-readable name for `tip` (`"Round"`, `"Square"`, `"Pixel 1px"`, `"Diamond"`, `"Dither"`).
#[must_use]
pub(super) const fn brush_tip_label(tip: BrushTip) -> &'static str {
    match tip {
        BrushTip::Round => "Round",
        BrushTip::Square => "Square",
        BrushTip::Pixel1px => "Pixel 1px",
        BrushTip::Diamond => "Diamond",
        BrushTip::Dither => "Dither",
    }
}

/// Compact 7x7 icons for top-bar, status, timeline, palette, and transform actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActionGlyph {
    Undo,
    Redo,
    Swap,
    Save,
    Saved,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "reserved #209 7x7 chrome kit glyph for #210")
    )]
    ZoomIn,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "reserved #209 7x7 chrome kit glyph for #210")
    )]
    ZoomOut,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "reserved #209 7x7 chrome kit glyph for #210")
    )]
    ZoomFit,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "reserved #209 7x7 chrome kit glyph for #210")
    )]
    PixelGrid,
    ChevronDown,
    ChevronUp,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "reserved #209 7x7 chrome kit glyph for #210")
    )]
    OmniBar,
    ResetColors,
    Plus,
    Minus,
    Clean,
    Modified,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "reserved #209 7x7 chrome kit glyph for #210")
    )]
    RotateCw,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "reserved #209 7x7 chrome kit glyph for #210")
    )]
    RotateCcw,
    FlipH,
    FlipV,
    Crop,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "reserved #209 7x7 chrome kit glyph for #210")
    )]
    Invert,
    Cut,
    Copy,
    Paste,
    ShapeOutline,
    ShapeFilled,
}

/// Returns a 7x7 pixel bitmap (`'#'` = primary, `'*'` = accent, `'.'` = off) for compact controls.
#[must_use]
pub(super) const fn action_bitmap(glyph: ActionGlyph) -> [&'static str; 7] {
    match glyph {
        ActionGlyph::Undo => [
            "..#....", ".#.....", "######.", ".#....#", "..#...#", ".....#.", "..###..",
        ],
        ActionGlyph::Redo => [
            "....#..", ".....#.", ".######", "#....#.", "#...#..", ".#.....", "..###..",
        ],
        ActionGlyph::Swap => [
            "....#..", ".#####.", "....#..", ".......", "..#....", ".#####.", "..#....",
        ],
        ActionGlyph::Save => [
            "#####..", "#..#.#.", "####..#", "#.....#", "#.###.#", "#.#.#.#", "#######",
        ],
        ActionGlyph::Saved => [
            ".......", "......#", ".....##", "#...##.", "##.##..", ".###...", "..#....",
        ],
        ActionGlyph::ZoomIn => [
            ".###...", "#.*.#..", "#***#..", "#.*.#..", ".###...", "....#..", ".....##",
        ],
        ActionGlyph::ZoomOut => [
            ".###...", "#...#..", "#***#..", "#...#..", ".###...", "....#..", ".....##",
        ],
        ActionGlyph::ZoomFit => [
            "##...##", "#.....#", ".......", "...*...", ".......", "#.....#", "##...##",
        ],
        ActionGlyph::PixelGrid => [
            ".#...#.", "#######", ".#...#.", ".#...#.", ".#...#.", "#######", ".#...#.",
        ],
        ActionGlyph::ChevronDown => [
            ".......", ".......", "#.....#", ".#...#.", "..#.#..", "...#...", ".......",
        ],
        ActionGlyph::ChevronUp => [
            ".......", "...#...", "..#.#..", ".#...#.", "#.....#", ".......", ".......",
        ],
        ActionGlyph::OmniBar => [
            ".......", "#......", ".#.....", "..#....", ".#.....", "#..***.", ".......",
        ],
        ActionGlyph::ResetColors => [
            "####...", "#..#...", "#..#...", "#..****", "####..*", "...*..*", "...****",
        ],
        ActionGlyph::Plus => [
            ".......", "...#...", "...#...", ".#####.", "...#...", "...#...", ".......",
        ],
        ActionGlyph::Minus => [
            ".......", ".......", ".......", ".#####.", ".......", ".......", ".......",
        ],
        ActionGlyph::Clean => [
            ".......", "...###.", "..#...#", ".#..*..", "..#...#", "...###.", ".......",
        ],
        ActionGlyph::Modified => [
            "...#...", "..###..", ".#####.", "###*###", ".#####.", "..###..", "...#...",
        ],
        ActionGlyph::RotateCw => [
            "..###..", ".#...#.", "#....##", "#...###", "#......", ".#...#.", "..###..",
        ],
        ActionGlyph::RotateCcw => [
            "..###..", ".#...#.", "##....#", "###...#", "......#", ".#...#.", "..###..",
        ],
        ActionGlyph::FlipH => [
            "...#...", ".#.#.#.", "##.#.##", "###.###", "##.#.##", ".#.#.#.", "...#...",
        ],
        ActionGlyph::FlipV => [
            "...#...", "..###..", ".#####.", ".......", "#######", ".#####.", "..###..",
        ],
        ActionGlyph::Crop => [
            ".#.....", "######.", ".#...#.", ".#...#.", ".#...#.", ".######", ".....#.",
        ],
        ActionGlyph::Invert => [
            "#######", "######.", "#####..", "####...", "###...#", "##...##", "#######",
        ],
        ActionGlyph::Cut => [
            "#.....#", ".#...#.", "..#.#..", "...#...", ".##.##.", "#.#.#.#", ".#...#.",
        ],
        ActionGlyph::Copy => [
            "####...", "#..#...", "#..####", "####..#", "...#..#", "...#..#", "...####",
        ],
        ActionGlyph::Paste => [
            "..###..", "##*#*##", "#.....#", "#..#..#", "#.###.#", "#..#..#", "#######",
        ],
        ActionGlyph::ShapeOutline => [
            "#######", "#.....#", "#.....#", "#.....#", "#.....#", "#.....#", "#######",
        ],
        ActionGlyph::ShapeFilled => [
            "#######", "#######", "#######", "#######", "#######", "#######", "#######",
        ],
    }
}

/// Returns a positive pixels-per-point scale factor, defaulting to `1.0` if non-positive.
pub(super) fn effective_pixels_per_point(painter: &egui::Painter) -> f32 {
    let raw_ppp = painter.pixels_per_point();
    if raw_ppp > 0.0 { raw_ppp } else { 1.0 }
}

/// Snaps a logical coordinate to the nearest physical device pixel boundary for `ppp`.
pub(super) fn snap_to_pixel(val: f32, ppp: f32) -> f32 {
    (val * ppp).round() / ppp
}

/// Returns `(ppp, cell)` where `cell` is `cell_points` rounded to at least 1 physical pixel.
fn physical_cell_metrics(painter: &egui::Painter, cell_points: f32) -> (f32, f32) {
    let ppp = effective_pixels_per_point(painter);
    let phys_cell = (cell_points.max(0.5) * ppp).round().max(1.0);
    (ppp, phys_cell / ppp)
}

/// Returns the logical size rendered by [`paint_bitmap_with`] for `rows` and `cell_points`.
pub(super) fn bitmap_logical_size(
    painter: &egui::Painter,
    rows: &[&str],
    cell_points: f32,
) -> egui::Vec2 {
    let row_count = rows.len();
    let col_count = rows.first().map_or(0, |row| row.len());
    if row_count == 0 || col_count == 0 {
        return egui::Vec2::ZERO;
    }
    let (_, cell) = physical_cell_metrics(painter, cell_points);
    #[expect(
        clippy::cast_precision_loss,
        reason = "icon grid dimensions are <= 16 pixels"
    )]
    egui::vec2(col_count as f32 * cell, row_count as f32 * cell)
}

/// Renders a crisp bitmap inside `bounds` snapped to physical-pixel cells, supporting
/// `'#'` (`primary`) and optional `'*'` (`accent`, falling back to `primary`).
pub(super) fn paint_bitmap_with(
    painter: &egui::Painter,
    bounds: egui::Rect,
    rows: &[&str],
    cell_points: f32,
    primary: egui::Color32,
    accent: Option<egui::Color32>,
) {
    let row_count = rows.len();
    let col_count = rows.first().map_or(0, |row| row.len());
    if row_count == 0 || col_count == 0 {
        return;
    }
    let (ppp, cell) = physical_cell_metrics(painter, cell_points);

    #[expect(
        clippy::cast_precision_loss,
        reason = "icon grid dimensions are <= 16 pixels"
    )]
    let (grid_w, grid_h) = (col_count as f32 * cell, row_count as f32 * cell);
    let origin_x = snap_to_pixel(grid_w.mul_add(-0.5, bounds.center().x), ppp)
        .clamp(bounds.min.x, (bounds.max.x - grid_w).max(bounds.min.x));
    let origin_y = snap_to_pixel(grid_h.mul_add(-0.5, bounds.center().y), ppp)
        .clamp(bounds.min.y, (bounds.max.y - grid_h).max(bounds.min.y));
    let accent_color = accent.unwrap_or(primary);

    // Emit pixel-exact quads via a single unfeathered `Mesh`: `epaint`'s feathered
    // `RectShape` collapses `1×1` physical-pixel rects to a zero-area point.
    let mut mesh = egui::Mesh::default();
    for (r, row) in rows.iter().enumerate() {
        for (c, byte) in row.bytes().enumerate() {
            let color = match byte {
                b'#' => primary,
                b'*' => accent_color,
                _ => continue,
            };
            #[expect(
                clippy::cast_precision_loss,
                reason = "icon grid coordinates are <= 16 pixels"
            )]
            let (x0, y0, x1, y1) = (
                (c as f32).mul_add(cell, origin_x),
                (r as f32).mul_add(cell, origin_y),
                ((c + 1) as f32).mul_add(cell, origin_x),
                ((r + 1) as f32).mul_add(cell, origin_y),
            );
            let cell_rect = egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1));
            mesh.add_colored_rect(cell_rect, color);
        }
    }
    if !mesh.vertices.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// Renders a crisp bitmap inside `bounds` snapped to physical-pixel cells.
pub(super) fn paint_bitmap(
    painter: &egui::Painter,
    bounds: egui::Rect,
    rows: &[&str],
    color: egui::Color32,
) {
    paint_bitmap_with(painter, bounds, rows, BASE_CELL_POINTS, color, None);
}

/// Renders the cute 5x5 pixel Crust brand mark in `bounds`.
pub(super) fn paint_brand_mark(painter: &egui::Painter, bounds: egui::Rect) {
    const LOGO: [&str; 5] = [".###.", "##..#", "#.*.#", "##..#", ".###."];
    let palette = theme::active_palette(painter.ctx());
    paint_bitmap_with(
        painter,
        bounds,
        &LOGO,
        BASE_CELL_POINTS,
        palette.accent_coral,
        Some(palette.spark),
    );
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crust_core::{BrushTip, Tool};
    use eframe::egui;

    use super::{
        ActionGlyph, action_bitmap, brush_dot_bitmap, brush_tip_bitmap, brush_tip_label,
        paint_bitmap, paint_bitmap_with, paint_brand_mark, tool_bitmap,
    };
    use crate::state::{BRUSH_PRESETS, brush_tip_code, tool_hotkey, tool_order};

    const ALL_ACTION_GLYPHS: [ActionGlyph; 28] = [
        ActionGlyph::Undo,
        ActionGlyph::Redo,
        ActionGlyph::Swap,
        ActionGlyph::Save,
        ActionGlyph::Saved,
        ActionGlyph::ZoomIn,
        ActionGlyph::ZoomOut,
        ActionGlyph::ZoomFit,
        ActionGlyph::PixelGrid,
        ActionGlyph::ChevronDown,
        ActionGlyph::ChevronUp,
        ActionGlyph::OmniBar,
        ActionGlyph::ResetColors,
        ActionGlyph::Plus,
        ActionGlyph::Minus,
        ActionGlyph::Clean,
        ActionGlyph::Modified,
        ActionGlyph::RotateCw,
        ActionGlyph::RotateCcw,
        ActionGlyph::FlipH,
        ActionGlyph::FlipV,
        ActionGlyph::Crop,
        ActionGlyph::Invert,
        ActionGlyph::Cut,
        ActionGlyph::Copy,
        ActionGlyph::Paste,
        ActionGlyph::ShapeOutline,
        ActionGlyph::ShapeFilled,
    ];

    #[test]
    fn brush_tip_bitmaps_codes_and_labels_are_distinct_and_uniform() {
        let mut seen_maps = HashSet::new();
        let mut seen_codes = HashSet::new();
        let mut seen_labels = HashSet::new();
        for tip in BrushTip::ALL {
            let map = brush_tip_bitmap(tip);
            assert!(seen_maps.insert(map), "duplicate bitmap for {tip:?}");
            assert!(seen_codes.insert(brush_tip_code(tip)));
            assert!(seen_labels.insert(brush_tip_label(tip)));
            let mut active = 0_usize;
            for row in map {
                assert_eq!(row.len(), 10);
                assert!(row.bytes().all(|b| matches!(b, b'#' | b'.')));
                active += row.bytes().filter(|&b| b == b'#').count();
            }
            assert!(active >= 10, "tip {tip:?} bitmap too sparse");
        }
        // Dither icon matches Round masked to checkerboard parity `((x ^ y) & 1) == 1`.
        let round = brush_tip_bitmap(BrushTip::Round);
        let dither = brush_tip_bitmap(BrushTip::Dither);
        for (y, (r_row, d_row)) in round.iter().zip(dither.iter()).enumerate() {
            for (x, (rb, db)) in r_row.bytes().zip(d_row.bytes()).enumerate() {
                let expected = if rb == b'#' && ((x ^ y) & 1) == 1 {
                    b'#'
                } else {
                    b'.'
                };
                assert_eq!(db, expected, "dither icon parity mismatch at ({x}, {y})");
            }
        }
    }

    #[test]
    fn brush_dot_bitmaps_are_distinct_symmetric_and_monotonic() {
        let mut seen = HashSet::new();
        let mut prev_count = 0_usize;
        for preset in BRUSH_PRESETS {
            let map = brush_dot_bitmap(preset);
            assert!(
                seen.insert(map),
                "duplicate brush dot bitmap for preset {preset}"
            );
            let mut count = 0_usize;
            for (r, row) in map.iter().enumerate() {
                assert_eq!(row.len(), 10);
                assert!(row.bytes().all(|b| matches!(b, b'#' | b'.')));
                let rev: String = row.chars().rev().collect();
                assert_eq!(*row, rev.as_str(), "row {r} of preset {preset} not H-sym");
                assert_eq!(
                    *row,
                    map[9 - r],
                    "row {r} of preset {preset} not V-symmetric"
                );
                count += row.bytes().filter(|&b| b == b'#').count();
            }
            assert!(
                count > prev_count,
                "preset {preset} count {count} should exceed {prev_count}"
            );
            prev_count = count;
        }
    }

    #[test]
    fn tool_bitmaps_and_hotkeys_are_distinct_and_uniform() {
        let mut seen_keys = HashSet::new();
        let mut seen_maps = HashSet::new();
        assert_eq!(tool_order().count(), 9);
        for tool in tool_order() {
            let key = tool_hotkey(tool);
            assert!(!key.is_empty());
            assert!(seen_keys.insert(key));
            let map = tool_bitmap(tool);
            assert!(seen_maps.insert(map));
            let mut active_pixels = 0_usize;
            for row in map {
                assert_eq!(row.len(), 10);
                active_pixels += row.bytes().filter(|&b| b == b'#').count();
            }
            assert!(active_pixels >= 8, "tool {tool:?} bitmap too sparse");
        }
    }

    #[test]
    fn action_bitmaps_and_painter_handle_empty_and_fractional_dpi() {
        let mut seen_maps = HashSet::new();
        for glyph in ALL_ACTION_GLYPHS {
            let map = action_bitmap(glyph);
            assert!(seen_maps.insert(map), "duplicate bitmap for {glyph:?}");
            let mut active_pixels = 0_usize;
            for row in map {
                assert_eq!(row.len(), 7);
                assert!(row.bytes().all(|b| matches!(b, b'#' | b'*' | b'.')));
                active_pixels += row.bytes().filter(|&b| matches!(b, b'#' | b'*')).count();
            }
            assert!(active_pixels >= 5, "action {glyph:?} bitmap too sparse");
        }

        let unique_accent = egui::Color32::from_rgb(0x12, 0xab, 0xcd);
        for scale in [1.0_f32, 1.25_f32] {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(scale);
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(24.0, 24.0));
                let painter = ui.painter();
                paint_bitmap(painter, rect, &[], egui::Color32::WHITE);
                paint_bitmap(
                    painter,
                    rect,
                    &tool_bitmap(Tool::Pencil),
                    egui::Color32::WHITE,
                );
                for glyph in [ActionGlyph::Undo, ActionGlyph::Save, ActionGlyph::Saved] {
                    paint_bitmap(painter, rect, &action_bitmap(glyph), egui::Color32::WHITE);
                }
                paint_brand_mark(painter, rect);
            });
            output.textures_delta.clear();

            // Isolate accent rendering so only `paint_bitmap_with` can emit `unique_accent`.
            let mut accent_out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(24.0, 24.0));
                paint_bitmap_with(
                    ui.painter(),
                    rect,
                    &action_bitmap(ActionGlyph::Modified),
                    1.0,
                    egui::Color32::WHITE,
                    Some(unique_accent),
                );
            });
            accent_out.textures_delta.clear();
            let painted_accent = accent_out.shapes.iter().any(|c| match &c.shape {
                egui::Shape::Mesh(m) => m.vertices.iter().any(|v| v.color == unique_accent),
                _ => false,
            });
            assert!(painted_accent, "expected '*' accent pixel at scale {scale}");
        }
    }

    #[test]
    fn compact_bitmap_snaps_to_physical_pixels_below_1x_dpi() {
        let ppp = 0.8_f32;
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        let bounds = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(7.0, 7.0));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_bitmap_with(
                ui.painter(),
                bounds,
                &action_bitmap(ActionGlyph::ChevronDown),
                1.0,
                egui::Color32::WHITE,
                None,
            );
        });
        output.textures_delta.clear();
        let rects: Vec<egui::Rect> = output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Mesh(m) => Some(
                    m.vertices
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|q| q.iter().all(|v| v.color == egui::Color32::WHITE))
                        .map(|q| egui::Rect::from_points(&[q[0].pos, q[1].pos, q[2].pos, q[3].pos]))
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!rects.is_empty());
        let expected_cell = 1.0 / ppp;
        for rect in rects {
            assert!(
                (rect.width() - expected_cell).abs() < 1e-4
                    && (rect.height() - expected_cell).abs() < 1e-4,
                "expected 1 physical pixel ({expected_cell} pt), got {:?}",
                rect.size()
            );
            let px = rect.min.x * ppp;
            let py = rect.min.y * ppp;
            assert!(
                (px - px.round()).abs() < 1e-3 && (py - py.round()).abs() < 1e-3,
                "expected integer physical origin, got ({px}, {py})"
            );
        }
    }
}
