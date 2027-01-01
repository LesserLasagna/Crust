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
/// Maximum supported text outline width in pixels.
pub const MAX_OUTLINE_WIDTH: u32 = 8;
/// Smallest supported integer text scale multiplier (`8px` glyphs).
pub const MIN_TEXT_SCALE: u32 = 1;
/// Largest supported integer text scale multiplier (`128px` glyphs).
pub const MAX_TEXT_SCALE: u32 = MAX_FONT_SIZE / GLYPH_HEIGHT;
/// Default integer text scale multiplier (`16px` glyphs).
pub const DEFAULT_TEXT_SCALE: u32 = DEFAULT_FONT_SIZE / GLYPH_HEIGHT;
/// Maximum number of characters allowed in a single text draw operation.
pub const MAX_TEXT_CHARS: usize = 4096;

/// Horizontal line alignment for multi-line text rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    /// Align each line's left edge to `origin.x`.
    Left,
    /// Center each line within the widest line's width.
    Center,
    /// Align each line's right edge to the widest line's right edge.
    Right,
}

impl TextAlign {
    /// All supported horizontal alignments in canonical wire order.
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];

    /// Returns the lowercase wire name (`"left"`, `"center"`, or `"right"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }

    /// Parses a lowercase wire alignment name (`"left"`, `"center"`, or `"right"`).
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

/// Full styling options for [`Canvas::draw_text_styled`] and
/// [`Canvas::copy_rgba_with_text_preview_styled`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextStyle {
    /// Foreground glyph fill color.
    pub color: Color,
    /// Requested font height in pixels (normalized to a multiple of [`GLYPH_HEIGHT`]).
    pub font_size: u32,
    /// Horizontal alignment for multi-line text.
    pub align: TextAlign,
    /// Outline thickness in pixels (`0` disables outline; clamped to [`MAX_OUTLINE_WIDTH`]).
    pub outline_width: u32,
    /// Outline stroke color when `outline_width > 0`.
    pub outline_color: Color,
}

impl TextStyle {
    /// Constructs a [`TextStyle`] with left alignment and no outline.
    #[must_use]
    pub const fn new(color: Color, font_size: u32) -> Self {
        Self {
            color,
            font_size,
            align: TextAlign::Left,
            outline_width: 0,
            outline_color: Color::BLACK,
        }
    }

    /// Returns `outline_width` clamped to `0..=MAX_OUTLINE_WIDTH`.
    #[must_use]
    pub fn clamped_outline_width(self) -> u32 {
        self.outline_width.min(MAX_OUTLINE_WIDTH)
    }
}

/// Horizontal advance per character in font pixels (the glyph plus one blank column).
const ADVANCE: u32 = GLYPH_WIDTH + 1;
/// Distance between the tops of consecutive lines in font pixels.
const LINE_HEIGHT: u32 = GLYPH_HEIGHT + 2;
/// Bitmap row array for a single glyph, derived from [`GLYPH_HEIGHT`].
type GlyphBitmap = [u8; GLYPH_HEIGHT as usize];

/// First character stored in [`FONT_TABLE`].
const FIRST_GLYPH: char = ' ';
/// Hollow box drawn for characters outside [`FONT_TABLE`].
const FALLBACK_GLYPH: GlyphBitmap = [
    0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111, 0b00000,
];

/// Glyph rows for `' '..='~'`; bit `4` of each row is the leftmost column.
#[rustfmt::skip]
const FONT_TABLE: [GlyphBitmap; 95] = [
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

/// Converts an integer bitmap text scale factor into a pixel font size
/// (`scale * GLYPH_HEIGHT`) using saturating multiplication.
#[must_use]
pub const fn font_size_for_scale(scale: u32) -> u32 {
    scale.saturating_mul(GLYPH_HEIGHT)
}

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

fn line_pixel_width_u64(chars: u64, scale: u64) -> u64 {
    if chars == 0 {
        0
    } else {
        chars
            .saturating_mul(u64::from(ADVANCE))
            .saturating_sub(1)
            .saturating_mul(scale)
    }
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
    let width = line_pixel_width_u64(widest, scale);
    let height = lines
        .saturating_mul(u64::from(LINE_HEIGHT))
        .saturating_sub(u64::from(LINE_HEIGHT - GLYPH_HEIGHT))
        .saturating_mul(scale);
    (
        u32::try_from(width).unwrap_or(u32::MAX),
        u32::try_from(height).unwrap_or(u32::MAX),
    )
}

/// Returns the `(width, height)` in pixels of [`Canvas::draw_text_styled`] for `text` and `style`.
///
/// Includes `2 * outline_width` padding when non-empty and outlined, or `(0, 0)` when empty.
#[must_use]
pub fn text_extent_styled(text: &str, style: TextStyle) -> (u32, u32) {
    if text.is_empty() {
        return (0, 0);
    }
    let (base_w, base_h) = text_extent(text, style.font_size);
    let pad = style.clamped_outline_width().saturating_mul(2);
    (base_w.saturating_add(pad), base_h.saturating_add(pad))
}

fn line_pixel_width(line: &str, scale: i64) -> i64 {
    let chars = u64::try_from(line.chars().count()).unwrap_or(u64::MAX);
    let s = u64::try_from(scale.max(0)).unwrap_or(0);
    i64::try_from(line_pixel_width_u64(chars, s)).unwrap_or(i64::MAX)
}

const fn line_origin_x(origin_x: i64, line_w: i64, max_w: i64, align: TextAlign) -> i64 {
    match align {
        TextAlign::Left => origin_x,
        TextAlign::Center => origin_x.saturating_add((max_w.saturating_sub(line_w)) / 2),
        TextAlign::Right => origin_x.saturating_add(max_w.saturating_sub(line_w)),
    }
}

/// Returns the bitmap rows for `c`, or [`FALLBACK_GLYPH`] when it has no glyph.
fn glyph(c: char) -> GlyphBitmap {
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
        self.draw_text_styled(origin, text, TextStyle::new(color, font_size))
    }

    /// Rasterizes `text` with `style` (multi-line alignment and optional circular outline
    /// stroke) at `origin`. Returns `true` if any pixel was written; otherwise the canvas,
    /// including its dirty flag, is unchanged.
    pub fn draw_text_styled(&mut self, origin: Point, text: &str, style: TextStyle) -> bool {
        if text.is_empty() {
            return false;
        }
        let scale = i64::from(font_scale(style.font_size));
        let outline_w = i64::from(style.clamped_outline_width());
        let max_w = text
            .split('\n')
            .map(|line| line_pixel_width(line, scale))
            .max()
            .unwrap_or(0);

        let mut wrote = false;
        if outline_w > 0 {
            wrote |= self.draw_text_pass(
                origin,
                text,
                scale,
                max_w,
                style.align,
                outline_w,
                style.outline_color,
            );
        }
        wrote |= self.draw_text_pass(origin, text, scale, max_w, style.align, 0, style.color);
        wrote
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "internal pass helper shares layout geometry across outline and fill passes"
    )]
    fn draw_text_pass(
        &mut self,
        origin: Point,
        text: &str,
        scale: i64,
        max_w: i64,
        align: TextAlign,
        outline_w: i64,
        color: Color,
    ) -> bool {
        let width = i64::from(self.width());
        let height = i64::from(self.height());
        let glyph_w = i64::from(GLYPH_WIDTH) * scale;
        let glyph_h = i64::from(GLYPH_HEIGHT) * scale;
        let mut wrote = false;
        let mut top = i64::from(origin.y);
        for line in text.split('\n') {
            if top - outline_w >= height {
                break;
            }
            if top + glyph_h + outline_w > 0 {
                let line_w = line_pixel_width(line, scale);
                let mut left = line_origin_x(i64::from(origin.x), line_w, max_w, align);
                for c in line.chars() {
                    if left - outline_w >= width {
                        break;
                    }
                    if left + glyph_w + outline_w > 0 {
                        wrote |= self.draw_glyph_pass(glyph(c), left, top, scale, outline_w, color);
                    }
                    left += i64::from(ADVANCE) * scale;
                }
            }
            top += i64::from(LINE_HEIGHT) * scale;
        }
        wrote
    }

    /// Draws one glyph bitmap (either solid fill when `outline_w == 0`, or circular outline
    /// dilation when `outline_w > 0`).
    fn draw_glyph_pass(
        &mut self,
        rows: GlyphBitmap,
        left: i64,
        top: i64,
        scale: i64,
        outline_w: i64,
        color: Color,
    ) -> bool {
        let mut wrote = false;
        for (row, bits) in (0_i64..).zip(rows) {
            let py = top + row * scale;
            for col in 0..GLYPH_WIDTH {
                if bits & (1 << (GLYPH_WIDTH - 1 - col)) != 0 {
                    let px = left + i64::from(col) * scale;
                    if outline_w == 0 {
                        wrote |= self.fill_clipped_rect(px, py, px + scale, py + scale, color);
                    } else {
                        let r2 = outline_w * outline_w;
                        for dy in -outline_w..=outline_w {
                            let rem = r2 - dy * dy;
                            let mut max_dx = 0_i64;
                            while (max_dx + 1) * (max_dx + 1) <= rem {
                                max_dx += 1;
                            }
                            wrote |= self.fill_clipped_rect(
                                px - max_dx,
                                py + dy,
                                px + scale + max_dx,
                                py + scale + dy,
                                color,
                            );
                        }
                    }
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
        self.copy_rgba_with_text_preview_styled(
            out,
            origin,
            text,
            TextStyle::new(color, font_size),
        );
    }

    /// Writes `self.as_rgba()` into `out` with `text` rasterized via [`Canvas::draw_text_styled`],
    /// without mutating `self` or its dirty flag and reusing `out`'s buffer.
    pub fn copy_rgba_with_text_preview_styled(
        &self,
        out: &mut Vec<u8>,
        origin: Point,
        text: &str,
        style: TextStyle,
    ) {
        self.copy_rgba_with_scratch(out, |preview| {
            let _ = preview.draw_text_styled(origin, text, style);
        });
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

    #[test]
    fn aligned_and_outlined_multiline_text_and_preview_match_commit() {
        use super::{TextAlign, TextStyle, text_extent_styled};

        let mut canvas = Canvas::new(48, 28, Color::WHITE).unwrap();
        canvas.mark_clean();
        let before = canvas.clone();

        let style = TextStyle {
            color: Color::RED,
            font_size: 8,
            align: TextAlign::Center,
            outline_width: 2,
            outline_color: Color::BLACK,
        };
        let (ext_w, ext_h) = text_extent_styled("I\nWWW", style);
        let (base_w, base_h) = text_extent("I\nWWW", 8);
        assert_eq!((ext_w, ext_h), (base_w + 4, base_h + 4));

        let mut preview = Vec::new();
        canvas.copy_rgba_with_text_preview_styled(&mut preview, Point::new(6, 4), "I\nWWW", style);
        assert_eq!(canvas, before);
        assert!(!canvas.is_dirty());

        let mut committed = canvas.clone();
        assert!(committed.draw_text_styled(Point::new(6, 4), "I\nWWW", style));
        assert_eq!(preview.as_slice(), committed.as_rgba());

        // Line 1 ("I", width 5) centered under "WWW" (width 17) -> offset (17 - 5) / 2 = 6 -> x = 12.
        // 'I' top row is 0b01110, so (13, 4) is foreground RED, and (13, 2) is outline BLACK.
        assert_eq!(committed.get_pixel(13, 4), Some(Color::RED));
        assert_eq!(committed.get_pixel(13, 2), Some(Color::BLACK));

        // Right alignment: "I" (width 5) under "WWW" (width 17) -> offset 12 -> x = 18.
        let mut right_canvas = Canvas::new(48, 28, Color::WHITE).unwrap();
        let right_style = TextStyle {
            align: TextAlign::Right,
            outline_width: 0,
            ..style
        };
        assert!(right_canvas.draw_text_styled(Point::new(6, 4), "I\nWWW", right_style));
        assert_eq!(right_canvas.get_pixel(19, 4), Some(Color::RED));
        assert_eq!(right_canvas.get_pixel(13, 4), Some(Color::WHITE));
    }
}
