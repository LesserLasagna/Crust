//! Pure-Rust pixel-art bitmap icons rendered on `egui::Painter` pixel grids.

use crust_core::Tool;
use eframe::egui;

use crate::theme;

const BASE_CELL_POINTS: f32 = 2.0;

/// Canonical single-key shortcut table shared by keyboard dispatch and tool badges.
pub(super) const TOOL_BINDINGS: [(Tool, egui::Key, &str); 9] = [
    (Tool::Pencil, egui::Key::B, "B"),
    (Tool::Eraser, egui::Key::E, "E"),
    (Tool::Fill, egui::Key::G, "G"),
    (Tool::Line, egui::Key::L, "L"),
    (Tool::Rect, egui::Key::R, "R"),
    (Tool::Ellipse, egui::Key::O, "O"),
    (Tool::Eyedropper, egui::Key::I, "I"),
    (Tool::Select, egui::Key::S, "S"),
    (Tool::Text, egui::Key::T, "T"),
];

/// Returns the single-key shortcut label displayed in tool tiles and tooltips.
#[must_use]
pub(super) fn tool_hotkey(tool: Tool) -> &'static str {
    TOOL_BINDINGS
        .iter()
        .find_map(|&(t, _, key)| (t == tool).then_some(key))
        .unwrap_or("")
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
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(
            dead_code,
            reason = "save status glyph is desktop-only until browser file I/O (#86)"
        )
    )]
    Save,
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(
            dead_code,
            reason = "saved status glyph is desktop-only until browser file I/O (#86)"
        )
    )]
    Saved,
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
        ActionGlyph::Save => [
            "#####..", "#..#.#.", "####..#", "#.....#", "#.###.#", "#.#.#.#", "#######",
        ],
        ActionGlyph::Saved => [
            ".......", "......#", ".....##", "#...##.", "##.##..", ".###...", "..#....",
        ],
    }
}

/// Renders a crisp bitmap inside `bounds` snapped to physical-pixel cells.
pub(super) fn paint_bitmap(
    painter: &egui::Painter,
    bounds: egui::Rect,
    rows: &[&str],
    color: egui::Color32,
) {
    let row_count = rows.len();
    let col_count = rows.first().map_or(0, |row| row.len());
    if row_count == 0 || col_count == 0 {
        return;
    }
    let ppp = painter.pixels_per_point().max(1.0);
    let phys_cell = (BASE_CELL_POINTS * ppp).round().max(1.0);
    let cell = phys_cell / ppp;

    #[expect(
        clippy::cast_precision_loss,
        reason = "icon grid dimensions are <= 16 pixels"
    )]
    let (grid_w, grid_h) = (col_count as f32 * cell, row_count as f32 * cell);
    let snap = |val: f32| (val * ppp).round() / ppp;
    let origin_x = snap(grid_w.mul_add(-0.5, bounds.center().x)).max(bounds.min.x);
    let origin_y = snap(grid_h.mul_add(-0.5, bounds.center().y)).max(bounds.min.y);

    for (r, row) in rows.iter().enumerate() {
        for (c, byte) in row.bytes().enumerate() {
            if byte == b'#' {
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
                painter.rect_filled(cell_rect, 0.0, color);
            }
        }
    }
}

/// Renders the cute 5x5 pixel Crust brand mark in `bounds`.
pub(super) fn paint_brand_mark(painter: &egui::Painter, bounds: egui::Rect) {
    const LOGO: [&str; 5] = [".###.", "##..#", "#...#", "##..#", ".###."];
    paint_bitmap(painter, bounds, &LOGO, theme::ACCENT_CORAL);
    let ppp = painter.pixels_per_point().max(1.0);
    let cell = (BASE_CELL_POINTS * ppp).round().max(1.0) / ppp;
    let snap = |val: f32| (val * ppp).round() / ppp;
    let dot_min = egui::pos2(
        snap(bounds.center().x - cell * 0.5),
        snap(bounds.center().y - cell * 0.5),
    );
    let dot = egui::Rect::from_min_size(dot_min, egui::vec2(cell, cell));
    painter.rect_filled(dot, 0.0, theme::SPARK);
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crust_core::Tool;
    use eframe::egui;

    use super::{
        ActionGlyph, TOOL_BINDINGS, action_bitmap, paint_bitmap, paint_brand_mark, tool_bitmap,
        tool_hotkey,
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
        let mut seen_egui_keys = HashSet::new();
        let mut seen_maps = HashSet::new();
        for (tool, egui_key, label) in TOOL_BINDINGS {
            assert_eq!(tool_hotkey(tool), label);
            assert!(seen_egui_keys.insert(egui_key));
        }
        for tool in ALL_TOOLS {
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
        for glyph in [
            ActionGlyph::Undo,
            ActionGlyph::Redo,
            ActionGlyph::Swap,
            ActionGlyph::Save,
            ActionGlyph::Saved,
        ] {
            let map = action_bitmap(glyph);
            assert!(seen_maps.insert(map));
            let mut active_pixels = 0_usize;
            for row in map {
                assert_eq!(row.len(), 7);
                assert!(row.bytes().all(|b| b == b'#' || b == b'.'));
                active_pixels += row.bytes().filter(|&b| b == b'#').count();
            }
            assert!(active_pixels >= 5, "action {glyph:?} bitmap too sparse");
        }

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
        }
    }
}
