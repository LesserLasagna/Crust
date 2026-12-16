//! Pure-Rust pixel-art bitmap icons rendered on `egui::Painter` pixel grids.

use crust_core::Tool;
use eframe::egui;

/// Returns the single-key shortcut label displayed in tool tiles and tooltips.
#[must_use]
pub(super) const fn tool_hotkey(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => "S",
        Tool::Pencil => "B",
        Tool::Eraser => "E",
        Tool::Fill => "G",
        Tool::Line => "L",
        Tool::Rect => "R",
        Tool::Ellipse => "O",
        Tool::Eyedropper => "I",
        Tool::Text => "T",
    }
}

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

/// Compact 7x7 icons for top-bar and palette utility actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActionGlyph {
    Undo,
    Redo,
    Swap,
}

/// Returns a 7x7 pixel bitmap for compact action controls.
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
    }
}

/// Renders a crisp pixel-snapped bitmap inside `bounds` centered on integer coordinates.
pub(super) fn paint_bitmap(
    painter: &egui::Painter,
    bounds: egui::Rect,
    rows: &[&str],
    pixel_size: f32,
    color: egui::Color32,
) {
    let row_count = rows.len();
    let col_count = rows.first().map_or(0, |row| row.len());
    if row_count == 0 || col_count == 0 {
        return;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "icon grid dimensions are <= 16 pixels"
    )]
    let (grid_w, grid_h) = (col_count as f32 * pixel_size, row_count as f32 * pixel_size);
    let origin_x = grid_w
        .mul_add(-0.5, bounds.center().x)
        .round()
        .max(bounds.min.x);
    let origin_y = grid_h
        .mul_add(-0.5, bounds.center().y)
        .round()
        .max(bounds.min.y);

    for (r, row) in rows.iter().enumerate() {
        for (c, byte) in row.bytes().enumerate() {
            if byte == b'#' {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "icon grid coordinates are <= 16 pixels"
                )]
                let min = egui::pos2(
                    (c as f32).mul_add(pixel_size, origin_x),
                    (r as f32).mul_add(pixel_size, origin_y),
                );
                let cell = egui::Rect::from_min_size(min, egui::vec2(pixel_size, pixel_size));
                painter.rect_filled(cell, 0.0, color);
            }
        }
    }
}

/// Renders the cute 5x5 pixel Crust brand mark in `bounds`.
pub(super) fn paint_brand_mark(
    painter: &egui::Painter,
    bounds: egui::Rect,
    primary: egui::Color32,
    spark: egui::Color32,
) {
    const LOGO: [&str; 5] = [".###.", "##..#", "#...#", "##..#", ".###."];
    paint_bitmap(painter, bounds, &LOGO, 2.0, primary);
    let dot = egui::Rect::from_min_size(
        egui::pos2(bounds.center().x - 1.0, bounds.center().y - 1.0),
        egui::vec2(2.0, 2.0),
    );
    painter.rect_filled(dot, 0.0, spark);
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crust_core::Tool;
    use eframe::egui;

    use super::{
        ActionGlyph, action_bitmap, paint_bitmap, paint_brand_mark, tool_bitmap, tool_hotkey,
    };

    const ALL_TOOLS: [Tool; 9] = [
        Tool::Select,
        Tool::Pencil,
        Tool::Eraser,
        Tool::Fill,
        Tool::Line,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Eyedropper,
        Tool::Text,
    ];

    #[test]
    fn tool_bitmaps_and_hotkeys_are_distinct_and_uniform() {
        let mut seen_keys = HashSet::new();
        let mut seen_maps = HashSet::new();
        for tool in ALL_TOOLS {
            assert!(seen_keys.insert(tool_hotkey(tool)));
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
    fn action_bitmaps_and_painter_handle_empty_and_valid_grids() {
        for glyph in [ActionGlyph::Undo, ActionGlyph::Redo, ActionGlyph::Swap] {
            let map = action_bitmap(glyph);
            for row in map {
                assert_eq!(row.len(), 7);
                assert!(row.bytes().all(|b| b == b'#' || b == b'.'));
            }
        }

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(20.0, 20.0));
            let painter = ui.painter();
            paint_bitmap(painter, rect, &[], 2.0, egui::Color32::WHITE);
            paint_bitmap(
                painter,
                rect,
                &tool_bitmap(Tool::Pencil),
                1.5,
                egui::Color32::WHITE,
            );
            paint_bitmap(
                painter,
                rect,
                &action_bitmap(ActionGlyph::Undo),
                1.5,
                egui::Color32::WHITE,
            );
            paint_brand_mark(painter, rect, egui::Color32::RED, egui::Color32::YELLOW);
        });
        output.textures_delta.clear();
    }
}
