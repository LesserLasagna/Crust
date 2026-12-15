//! Built-in pure-Rust bitmap font and crisp text rasterization on [`Canvas`].
//!
//! Glyphs are compiled-in 5x8 bitmaps covering printable ASCII (`' '..='~'`); every
//! other character except `'\n'` draws a hollow box. Each font pixel is scaled to a
//! `scale x scale` block, so text stays sharp at every supported size.

use crate::canvas::{Canvas, Point};
use crate::color::Color;

/// Width of one glyph bitmap in font pixels.
pub const GLYPH_WIDTH: u32 = 5;
/// Height of one glyph bitmap in font pixels (rows `0..=6` above the baseline, row `7`
/// for descenders).
pub const GLYPH_HEIGHT: u32 = 8;
/// Smallest supported font size in pixels (one canvas pixel per font pixel).
pub const MIN_FONT_SIZE: u32 = GLYPH_HEIGHT;
/// Largest supported font size in pixels (sixteen canvas pixels per font pixel).
pub const MAX_FONT_SIZE: u32 = 128;
/// Font size used when the application starts.
pub const DEFAULT_FONT_SIZE: u32 = 16;

/// Horizontal advance per character in font pixels (the glyph plus one blank column).
const ADVANCE: u32 = GLYPH_WIDTH + 1;
/// Distance between the tops of consecutive lines in font pixels.
const LINE_HEIGHT: u32 = GLYPH_HEIGHT + 2;
/// First character stored in [`FONT_TABLE`].
const FIRST_GLYPH: char = ' ';
/// Hollow box drawn for characters outside [`FONT_TABLE`].
const FALLBACK_GLYPH: [u8; 8] = [
    0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111, 0b00000,
];

/// Glyph rows for `' '..='~'`; bit `4` of each row is the leftmost column.
#[rustfmt::skip]
const FONT_TABLE: [[u8; 8]; 95] = [
    [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000], // ' '
    [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100, 0b00000], // '!'
    [0b01010, 0b01010, 0b01010, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000], // '"'
    [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010, 0b00000], // '#'
    [0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100, 0b00000], // '$'
    [0b11000, 0b11001, 0b00010, 0b00100, 0b01000, 0b10011, 0b00011, 0b00000], // '%'
    [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101, 0b00000], // '&'
    [0b01100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000], // '\''
    [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010, 0b00000], // '('
    [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000, 0b00000], // ')'
    [0b00000, 0b00100, 0b10101, 0b01110, 0b10101, 0b00100, 0b00000, 0b00000], // '*'
    [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000, 0b00000], // '+'
    [0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b00100, 0b01000, 0b00000], // ','
    [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000, 0b00000], // '-'
    [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100, 0b00000], // '.'
    [0b00000, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b00000, 0b00000], // '/'
    [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110, 0b00000], // '0'
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110, 0b00000], // '1'
    [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111, 0b00000], // '2'
    [0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110, 0b00000], // '3'
    [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010, 0b00000], // '4'
    [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110, 0b00000], // '5'
    [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110, 0b00000], // '6'
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00000], // '7'
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110, 0b00000], // '8'
    [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100, 0b00000], // '9'
    [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000, 0b00000], // ':'
    [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b00100, 0b01000, 0b00000], // ';'
    [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010, 0b00000], // '<'
    [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000], // '='
    [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000, 0b00000], // '>'
    [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b00000, 0b00100, 0b00000], // '?'
    [0b01110, 0b10001, 0b00001, 0b01101, 0b10101, 0b10101, 0b01110, 0b00000], // '@'
    [0b01110, 0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b00000], // 'A'
    [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110, 0b00000], // 'B'
    [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110, 0b00000], // 'C'
    [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100, 0b00000], // 'D'
    [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111, 0b00000], // 'E'
    [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000, 0b00000], // 'F'
    [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111, 0b00000], // 'G'
    [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001, 0b00000], // 'H'
    [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110, 0b00000], // 'I'
    [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100, 0b00000], // 'J'
    [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001, 0b00000], // 'K'
    [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111, 0b00000], // 'L'
    [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001, 0b00000], // 'M'
    [0b10001, 0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b00000], // 'N'
    [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110, 0b00000], // 'O'
    [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000, 0b00000], // 'P'
    [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101, 0b00000], // 'Q'
    [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001, 0b00000], // 'R'
    [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110, 0b00000], // 'S'
    [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000], // 'T'
    [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110, 0b00000], // 'U'
    [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100, 0b00000], // 'V'
    [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010, 0b00000], // 'W'
    [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001, 0b00000], // 'X'
    [0b10001, 0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00000], // 'Y'
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111, 0b00000], // 'Z'
    [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110, 0b00000], // '['
    [0b00000, 0b10000, 0b01000, 0b00100, 0b00010, 0b00001, 0b00000, 0b00000], // '\\'
    [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110, 0b00000], // ']'
    [0b00100, 0b01010, 0b10001, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000], // '^'
    [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111, 0b00000], // '_'
    [0b01000, 0b00100, 0b00010, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000], // '`'
    [0b00000, 0b00000, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111, 0b00000], // 'a'
    [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b11110, 0b00000], // 'b'
    [0b00000, 0b00000, 0b01110, 0b10000, 0b10000, 0b10001, 0b01110, 0b00000], // 'c'
    [0b00001, 0b00001, 0b01101, 0b10011, 0b10001, 0b10001, 0b01111, 0b00000], // 'd'
    [0b00000, 0b00000, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110, 0b00000], // 'e'
    [0b00110, 0b01001, 0b01000, 0b11100, 0b01000, 0b01000, 0b01000, 0b00000], // 'f'
    [0b00000, 0b00000, 0b01111, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110], // 'g'
    [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001, 0b00000], // 'h'
    [0b00100, 0b00000, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110, 0b00000], // 'i'
    [0b00010, 0b00000, 0b00110, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100], // 'j'
    [0b10000, 0b10000, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b00000], // 'k'
    [0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110, 0b00000], // 'l'
    [0b00000, 0b00000, 0b11010, 0b10101, 0b10101, 0b10001, 0b10001, 0b00000], // 'm'
    [0b00000, 0b00000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001, 0b00000], // 'n'
    [0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110, 0b00000], // 'o'
    [0b00000, 0b00000, 0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000], // 'p'
    [0b00000, 0b00000, 0b01111, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001], // 'q'
    [0b00000, 0b00000, 0b10110, 0b11001, 0b10000, 0b10000, 0b10000, 0b00000], // 'r'
    [0b00000, 0b00000, 0b01110, 0b10000, 0b01110, 0b00001, 0b11110, 0b00000], // 's'
    [0b01000, 0b01000, 0b11100, 0b01000, 0b01000, 0b01001, 0b00110, 0b00000], // 't'
    [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101, 0b00000], // 'u'
    [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100, 0b00000], // 'v'
    [0b00000, 0b00000, 0b10001, 0b10001, 0b10101, 0b10101, 0b01010, 0b00000], // 'w'
    [0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b00000], // 'x'
    [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110], // 'y'
    [0b00000, 0b00000, 0b11111, 0b00010, 0b00100, 0b01000, 0b11111, 0b00000], // 'z'
    [0b00010, 0b00100, 0b00100, 0b01000, 0b00100, 0b00100, 0b00010, 0b00000], // '{'
    [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000], // '|'
    [0b01000, 0b00100, 0b00100, 0b00010, 0b00100, 0b00100, 0b01000, 0b00000], // '}'
    [0b00000, 0b00000, 0b01000, 0b10101, 0b00010, 0b00000, 0b00000, 0b00000], // '~'
];

/// Returns the per-pixel scale for `font_size`, clamped to
/// `MIN_FONT_SIZE..=MAX_FONT_SIZE` and rounded down to a multiple of
/// [`GLYPH_HEIGHT`].
#[must_use]
pub fn font_scale(font_size: u32) -> u32 {
    font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE) / GLYPH_HEIGHT
}

/// Returns the font size actually rendered for `font_size`: clamped to
/// `MIN_FONT_SIZE..=MAX_FONT_SIZE` and rounded down to a multiple of
/// [`GLYPH_HEIGHT`].
#[must_use]
pub fn normalize_font_size(font_size: u32) -> u32 {
    font_scale(font_size) * GLYPH_HEIGHT
}

/// Returns the `(width, height)` in pixels of the block [`Canvas::draw_text`] lays out
/// for `text` at `font_size`, or `(0, 0)` for an empty string. Values saturate at
/// `u32::MAX`.
#[must_use]
pub fn text_extent(text: &str, font_size: u32) -> (u32, u32) {
    if text.is_empty() {
        return (0, 0);
    }
    let scale = u64::from(font_scale(font_size));
    let mut lines: u64 = 0;
    let mut widest: u64 = 0;
    for line in text.split('\n') {
        lines = lines.saturating_add(1);
        widest = widest.max(u64::try_from(line.chars().count()).unwrap_or(u64::MAX));
    }
    let width = if widest == 0 {
        0
    } else {
        widest
            .saturating_mul(u64::from(ADVANCE))
            .saturating_sub(1)
            .saturating_mul(scale)
    };
    let height = lines
        .saturating_mul(u64::from(LINE_HEIGHT))
        .saturating_sub(u64::from(LINE_HEIGHT - GLYPH_HEIGHT))
        .saturating_mul(scale);
    (
        u32::try_from(width).unwrap_or(u32::MAX),
        u32::try_from(height).unwrap_or(u32::MAX),
    )
}

/// Returns the bitmap rows for `c`, or [`FALLBACK_GLYPH`] when it has no glyph.
fn glyph(c: char) -> [u8; 8] {
    u32::from(c)
        .checked_sub(u32::from(FIRST_GLYPH))
        .and_then(|offset| usize::try_from(offset).ok())
        .and_then(|index| FONT_TABLE.get(index))
        .copied()
        .unwrap_or(FALLBACK_GLYPH)
}

impl Canvas {
    /// Rasterizes `text` in `color` with its top-left corner at `origin`, using the
    /// built-in bitmap font at `font_size` (see [`font_scale`]). `'\n'` starts a new
    /// line; pixels outside the canvas are clipped. Returns `true` if any pixel was
    /// written; otherwise the canvas, including its dirty flag, is unchanged.
    pub fn draw_text(&mut self, origin: Point, text: &str, color: Color, font_size: u32) -> bool {
        let scale = i64::from(font_scale(font_size));
        let width = i64::from(self.width());
        let height = i64::from(self.height());
        let glyph_w = i64::from(GLYPH_WIDTH) * scale;
        let glyph_h = i64::from(GLYPH_HEIGHT) * scale;
        let mut wrote = false;
        let mut top = i64::from(origin.y);
        for line in text.split('\n') {
            if top >= height {
                break;
            }
            if top + glyph_h > 0 {
                let mut left = i64::from(origin.x);
                for c in line.chars() {
                    if left >= width {
                        break;
                    }
                    if left + glyph_w > 0 {
                        wrote |= self.draw_glyph(glyph(c), left, top, scale, color);
                    }
                    left += i64::from(ADVANCE) * scale;
                }
            }
            top += i64::from(LINE_HEIGHT) * scale;
        }
        wrote
    }

    /// Draws one glyph bitmap with its top-left corner at `(left, top)`.
    fn draw_glyph(&mut self, rows: [u8; 8], left: i64, top: i64, scale: i64, color: Color) -> bool {
        let mut wrote = false;
        for (row, bits) in (0_i64..).zip(rows) {
            for col in 0..GLYPH_WIDTH {
                if bits & (1 << (GLYPH_WIDTH - 1 - col)) != 0 {
                    let x = left + i64::from(col) * scale;
                    wrote |= self.fill_block(x, top + row * scale, scale, color);
                }
            }
        }
        wrote
    }

    /// Fills the `size x size` block at `(x, y)`, clipped to the canvas.
    fn fill_block(&mut self, x: i64, y: i64, size: i64, color: Color) -> bool {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + size).min(i64::from(self.width()));
        let y1 = (y + size).min(i64::from(self.height()));
        let mut wrote = false;
        for py in y0..y1 {
            for px in x0..x1 {
                if let (Ok(px), Ok(py)) = (i32::try_from(px), i32::try_from(py)) {
                    wrote |= self.set_pixel(px, py, color);
                }
            }
        }
        wrote
    }

    /// Writes `self.as_rgba()` into `out` with `text` rasterized exactly as
    /// [`Canvas::draw_text`] would commit it, without mutating `self` or its dirty flag
    /// and reusing `out`'s buffer.
    pub fn copy_rgba_with_text_preview(
        &self,
        out: &mut Vec<u8>,
        origin: Point,
        text: &str,
        color: Color,
        font_size: u32,
    ) {
        out.clear();
        out.extend_from_slice(self.as_rgba());
        let buf = std::mem::take(out);
        if let Ok(mut preview) = Self::from_rgba(self.width(), self.height(), buf) {
            let _ = preview.draw_text(origin, text, color, font_size);
            *out = preview.into_rgba();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DEFAULT_FONT_SIZE, MAX_FONT_SIZE, MIN_FONT_SIZE, font_scale, glyph, normalize_font_size,
        text_extent,
    };
    use crate::canvas::{Canvas, Point};
    use crate::color::Color;

    fn art(canvas: &Canvas) -> Vec<String> {
        (0..i32::try_from(canvas.height()).unwrap())
            .map(|y| {
                (0..i32::try_from(canvas.width()).unwrap())
                    .map(|x| match canvas.get_pixel(x, y) {
                        Some(Color::BLACK) => '#',
                        _ => '.',
                    })
                    .collect()
            })
            .collect()
    }

    fn black_count(canvas: &Canvas) -> usize {
        art(canvas)
            .iter()
            .map(|row| row.chars().filter(|&c| c == '#').count())
            .sum()
    }

    #[test]
    fn font_size_clamps_and_rounds_down_to_glyph_multiples() {
        assert_eq!(font_scale(0), 1);
        assert_eq!(font_scale(MIN_FONT_SIZE), 1);
        assert_eq!(font_scale(15), 1);
        assert_eq!(font_scale(DEFAULT_FONT_SIZE), 2);
        assert_eq!(font_scale(MAX_FONT_SIZE), 16);
        assert_eq!(font_scale(u32::MAX), 16);
        assert_eq!(normalize_font_size(3), 8);
        assert_eq!(normalize_font_size(23), 16);
        assert_eq!(normalize_font_size(24), 24);
        assert_eq!(normalize_font_size(1_000), 128);
    }

    #[test]
    fn text_extent_measures_lines_characters_and_scale() {
        assert_eq!(text_extent("", 8), (0, 0));
        assert_eq!(text_extent("A", 8), (5, 8));
        assert_eq!(text_extent("Hi!", 8), (17, 8));
        assert_eq!(text_extent("Hi!", 16), (34, 16));
        assert_eq!(text_extent("ab\nlonger\n", 8), (35, 28));
        assert_eq!(text_extent("\n", 24), (0, 54));
        assert_eq!(text_extent("é", 8), (5, 8));
    }

    #[test]
    fn letter_a_rasterizes_its_exact_bitmap_at_scale_one() {
        let mut canvas = Canvas::new(7, 9, Color::WHITE).unwrap();
        assert!(canvas.draw_text(Point::new(1, 1), "A", Color::BLACK, 8));
        assert!(canvas.is_dirty());
        assert_eq!(
            art(&canvas),
            [
                ".......", "..###..", ".#...#.", ".#...#.", ".#...#.", ".#####.", ".#...#.",
                ".#...#.", ".......",
            ]
        );
    }

    #[test]
    fn scaled_glyphs_become_square_blocks_of_the_bitmap() {
        let mut small = Canvas::new(5, 8, Color::WHITE).unwrap();
        assert!(small.draw_text(Point::new(0, 0), "g", Color::BLACK, 8));
        let mut large = Canvas::new(15, 24, Color::WHITE).unwrap();
        assert!(large.draw_text(Point::new(0, 0), "g", Color::BLACK, 31));
        for y in 0..24 {
            for x in 0..15 {
                assert_eq!(
                    large.get_pixel(x, y),
                    small.get_pixel(x / 3, y / 3),
                    "({x}, {y})"
                );
            }
        }
        // `g` reaches into the descender row.
        assert_eq!(small.get_pixel(1, 7), Some(Color::BLACK));
        assert_eq!(art(&small)[0], ".....");
    }

    #[test]
    fn characters_advance_six_columns_and_lines_advance_ten_rows() {
        let mut canvas = Canvas::new(12, 18, Color::WHITE).unwrap();
        assert!(canvas.draw_text(Point::new(0, 0), "||\n_", Color::BLACK, 8));
        for y in 0..7 {
            assert_eq!(canvas.get_pixel(2, y), Some(Color::BLACK));
            assert_eq!(canvas.get_pixel(8, y), Some(Color::BLACK));
        }
        for x in 0..5 {
            assert_eq!(canvas.get_pixel(x, 16), Some(Color::BLACK));
        }
        assert_eq!(black_count(&canvas), 7 + 7 + 5);
    }

    #[test]
    fn unknown_characters_draw_the_fallback_box() {
        let mut canvas = Canvas::new(5, 8, Color::WHITE).unwrap();
        assert!(canvas.draw_text(Point::new(0, 0), "€", Color::BLACK, 8));
        assert_eq!(
            art(&canvas),
            [
                "#####", "#...#", "#...#", "#...#", "#...#", "#...#", "#####", "....."
            ]
        );
        assert_eq!(glyph('\t'), glyph('\u{7f}'));
        assert_ne!(glyph('~'), glyph('\u{7f}'));
    }

    #[test]
    fn blank_and_fully_offscreen_text_leaves_the_canvas_clean() {
        let mut canvas = Canvas::new(16, 16, Color::WHITE).unwrap();
        assert!(!canvas.draw_text(Point::new(1, 1), "", Color::BLACK, 8));
        assert!(!canvas.draw_text(Point::new(1, 1), "   \n ", Color::BLACK, 64));
        assert!(!canvas.draw_text(Point::new(-40, 2), "AB", Color::BLACK, 16));
        assert!(!canvas.draw_text(Point::new(2, -100), "A\nB", Color::BLACK, 16));
        assert!(!canvas.draw_text(Point::new(16, 0), "A", Color::BLACK, 8));
        assert!(!canvas.draw_text(Point::new(0, 16), "A", Color::BLACK, 8));
        assert!(!canvas.draw_text(Point::new(i32::MAX, i32::MAX), "A", Color::BLACK, 128));
        assert!(!canvas.draw_text(Point::new(i32::MIN, i32::MIN), "A", Color::BLACK, 128));
        assert!(!canvas.is_dirty());
        assert_eq!(black_count(&canvas), 0);
    }

    #[test]
    fn partially_offscreen_text_is_clipped() {
        let mut canvas = Canvas::new(4, 4, Color::WHITE).unwrap();
        assert!(canvas.draw_text(Point::new(-2, -3), "H", Color::BLACK, 8));
        assert_eq!(art(&canvas), ["###.", "..#.", "..#.", "..#."]);

        let mut long_text = Canvas::new(32, 32, Color::WHITE).unwrap();
        let long = "W".repeat(10_000);
        let two_lines = format!("{long}\nM");
        assert!(long_text.draw_text(Point::new(0, -10), &two_lines, Color::BLACK, 8));
        assert_eq!(long_text.get_pixel(0, 0), Some(Color::BLACK));
        assert_eq!(long_text.get_pixel(0, 31), Some(Color::WHITE));
        assert!(!long_text.draw_text(Point::new(i32::MIN, 20), &long, Color::BLACK, 128));
    }

    #[test]
    fn text_preview_matches_commit_without_mutating_the_canvas() {
        let mut canvas = Canvas::new(40, 24, Color::WHITE).unwrap();
        canvas.set_pixel(0, 0, Color::RED);
        canvas.mark_clean();
        let before = canvas.clone();

        let mut buf = vec![1, 2, 3];
        canvas.copy_rgba_with_text_preview(&mut buf, Point::new(2, 3), "Ok?", Color::BLUE, 16);
        assert_eq!(canvas, before);
        assert!(!canvas.is_dirty());

        let mut committed = canvas.clone();
        assert!(committed.draw_text(Point::new(2, 3), "Ok?", Color::BLUE, 16));
        assert_eq!(buf.as_slice(), committed.as_rgba());
        assert_ne!(buf.as_slice(), canvas.as_rgba());

        canvas.copy_rgba_with_text_preview(&mut buf, Point::new(2, 3), "", Color::BLUE, 16);
        assert_eq!(buf.as_slice(), canvas.as_rgba());
    }
}
