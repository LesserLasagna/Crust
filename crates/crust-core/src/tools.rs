//! Drawing tools, stroke styling, and headless rasterization routines on [`Canvas`].

use crate::canvas::{Canvas, Point};
use crate::color::Color;

/// Maximum bounding-box span for direct Zingl ellipse stepping; larger boxes
/// use per-visible-row/column intersection sampling so execution stays bounded.
const ZINGL_MAX_SPAN: i64 = 100_000;

/// Maximum number of `(x, y)` seeds kept on the live scanline flood-fill stack
/// before overflowing into a deduplicated 1-bit-per-pixel pending bitset.
const MAX_FLOOD_FILL_STACK: usize = 16_384;

/// Deduplicated 1-bit-per-pixel pending seed set used only when a pathological
/// fill exceeds [`MAX_FLOOD_FILL_STACK`]. Tracks nonempty bitmap words in
/// `active_words` so refills stay `O(1)` amortized even for sparse overflow patterns.
struct SeedBitset {
    bits: Vec<u64>,
    active_words: Vec<usize>,
    width: usize,
    height: usize,
    remaining: usize,
}

impl SeedBitset {
    fn new(width: usize, height: usize) -> Self {
        let words = width.saturating_mul(height).div_ceil(64);
        Self {
            bits: vec![0; words],
            active_words: Vec::new(),
            width,
            height,
            remaining: 0,
        }
    }

    fn set(&mut self, x: i32, y: i32) {
        let (Ok(ux), Ok(uy)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if ux >= self.width || uy >= self.height {
            return;
        }
        let Some(index) = uy
            .checked_mul(self.width)
            .and_then(|row| row.checked_add(ux))
        else {
            return;
        };
        let word_idx = index / 64;
        let mask = 1_u64 << (index % 64);
        if let Some(word) = self.bits.get_mut(word_idx)
            && (*word & mask) == 0
        {
            if *word == 0 {
                self.active_words.push(word_idx);
            }
            *word |= mask;
            self.remaining += 1;
        }
    }

    fn drain_into<F>(&mut self, stack: &mut Vec<(i32, i32)>, mut keep: F)
    where
        F: FnMut(i32, i32) -> bool,
    {
        while stack.len() < MAX_FLOOD_FILL_STACK
            && let Some(word_idx) = self.active_words.pop()
        {
            let Some(slot) = self.bits.get_mut(word_idx) else {
                continue;
            };
            let mut word = *slot;
            while word != 0 && stack.len() < MAX_FLOOD_FILL_STACK {
                let bit = word.trailing_zeros();
                word &= !(1_u64 << bit);
                self.remaining -= 1;
                if let Ok(bit_usize) = usize::try_from(bit) {
                    let index = word_idx * 64 + bit_usize;
                    let ux = index % self.width;
                    let uy = index / self.width;
                    if let (Ok(x), Ok(y)) = (i32::try_from(ux), i32::try_from(uy))
                        && keep(x, y)
                    {
                        stack.push((x, y));
                    }
                }
            }
            *slot = word;
            if word != 0 {
                self.active_words.push(word_idx);
            }
        }
    }
}

/// Bounded scanline flood-fill seed container capping live stack growth at
/// [`MAX_FLOOD_FILL_STACK`] entries and deduplicating overflow seeds in a lazy bitset.
struct SeedQueue {
    stack: Vec<(i32, i32)>,
    pending: Option<SeedBitset>,
    width: usize,
    height: usize,
}

impl SeedQueue {
    fn new(origin: (i32, i32), width: usize, height: usize) -> Self {
        Self {
            stack: vec![origin],
            pending: None,
            width,
            height,
        }
    }

    fn push(&mut self, x: i32, y: i32) {
        if self.stack.len() < MAX_FLOOD_FILL_STACK {
            self.stack.push((x, y));
        } else {
            let pending = self
                .pending
                .get_or_insert_with(|| SeedBitset::new(self.width, self.height));
            pending.set(x, y);
        }
    }

    fn pop<F>(&mut self, keep: F) -> Option<(i32, i32)>
    where
        F: FnMut(i32, i32) -> bool,
    {
        if self.stack.is_empty()
            && let Some(pending) = &mut self.pending
        {
            pending.drain_into(&mut self.stack, keep);
        }
        self.stack.pop()
    }
}

/// Available painting tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tool {
    /// Freehand pixel/brush stroke using the active foreground color.
    #[default]
    Pencil,
    /// Freehand pixel/brush stroke using the background/erase color.
    Eraser,
    /// Iterative scanline flood fill of a connected region.
    Fill,
    /// Straight line segment between two drag endpoints.
    Line,
    /// Axis-aligned rectangle (outline or filled).
    Rect,
    /// Axis-aligned ellipse inscribed in a bounding box (outline or filled).
    Ellipse,
    /// Samples the pixel color under the pointer.
    Eyedropper,
    /// Rectangular region selection and floating move.
    Select,
    /// Places bitmap text at a clicked point (see [`Canvas::draw_text`]).
    Text,
}

/// Stroke thickness and fill parameters for rasterization tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StrokeStyle {
    /// Brush or outline diameter in pixels (values `< 1` are treated as `1`).
    pub size: u16,
    /// Whether `Rect` and `Ellipse` fill their interiors (`true`) or draw outlines (`false`).
    pub filled: bool,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            size: 1,
            filled: false,
        }
    }
}

impl StrokeStyle {
    /// Creates a [`StrokeStyle`] with `size` clamped to at least `1`.
    #[must_use]
    pub const fn new(size: u16, filled: bool) -> Self {
        Self {
            size: if size == 0 { 1 } else { size },
            filled,
        }
    }

    /// Returns `self.size` clamped to at least `1`.
    #[must_use]
    pub const fn effective_size(self) -> u16 {
        if self.size == 0 { 1 } else { self.size }
    }
}

/// Updates Liang-Barsky entry/exit fraction against one clip edge `p * t <= q`.
/// Returns `false` if the segment is completely rejected.
const fn clip_edge(
    p: i128,
    q: i128,
    num0: &mut i128,
    den0: &mut i128,
    num1: &mut i128,
    den1: &mut i128,
) -> bool {
    if p == 0 {
        return q >= 0;
    }
    if p < 0 {
        let neg_p = -p;
        let neg_q = -q;
        if neg_q * *den0 > *num0 * neg_p {
            *num0 = neg_q;
            *den0 = neg_p;
        }
    } else if q * *den1 < *num1 * p {
        *num1 = q;
        *den1 = p;
    }
    *num0 * *den1 <= *num1 * *den0
}

/// Clips a segment `(from, to)` against `[min_x, max_x] x [min_y, max_y]` using
/// exact `i128` Liang-Barsky arithmetic.
fn clip_segment(
    from: Point,
    to: Point,
    min_x: i64,
    max_x: i64,
    min_y: i64,
    max_y: i64,
) -> Option<(i64, i64, i64, i64)> {
    let x0 = i128::from(from.x);
    let y0 = i128::from(from.y);
    let x1 = i128::from(to.x);
    let y1 = i128::from(to.y);

    let dx = x1 - x0;
    let dy = y1 - y0;

    let mut num0: i128 = 0;
    let mut den0: i128 = 1;
    let mut num1: i128 = 1;
    let mut den1: i128 = 1;

    if !clip_edge(
        -dx,
        x0 - i128::from(min_x),
        &mut num0,
        &mut den0,
        &mut num1,
        &mut den1,
    ) || !clip_edge(
        dx,
        i128::from(max_x) - x0,
        &mut num0,
        &mut den0,
        &mut num1,
        &mut den1,
    ) || !clip_edge(
        -dy,
        y0 - i128::from(min_y),
        &mut num0,
        &mut den0,
        &mut num1,
        &mut den1,
    ) || !clip_edge(
        dy,
        i128::from(max_y) - y0,
        &mut num0,
        &mut den0,
        &mut num1,
        &mut den1,
    ) {
        return None;
    }

    let cx0 = i64::try_from(x0 + (dx * num0) / den0).ok()?;
    let cy0 = i64::try_from(y0 + (dy * num0) / den0).ok()?;
    let cx1 = i64::try_from(x0 + (dx * num1) / den1).ok()?;
    let cy1 = i64::try_from(y0 + (dy * num1) / den1).ok()?;
    Some((cx0, cy0, cx1, cy1))
}

/// Checks whether `(x, y)` lies inside or on the ellipse inscribed in `[min_x, max_x] x [min_y, max_y]`.
fn point_in_ellipse(x: i64, y: i64, min_x: i64, max_x: i64, min_y: i64, max_y: i64) -> bool {
    let cx = i128::from(min_x) + i128::from(max_x);
    let cy = i128::from(min_y) + i128::from(max_y);
    let a = i128::from(max_x - min_x).unsigned_abs();
    let b = i128::from(max_y - min_y).unsigned_abs();
    let dx = (2 * i128::from(x) - cx).unsigned_abs();
    let dy = (2 * i128::from(y) - cy).unsigned_abs();

    let a2 = a * a;
    let b2 = b * b;
    let limit = a2 * b2;
    let term_x = dx * dx * b2;
    let term_y = dy * dy * a2;
    term_x <= limit - term_y
}

impl Canvas {
    /// Rasterizes a circular brush stamp of diameter `size.max(1)` centered at `center`.
    pub fn draw_brush_stamp(&mut self, center: Point, color: Color, size: u16) {
        let d = i64::from(size.max(1));
        if d == 1 {
            let _ = self.set_pixel(center.x, center.y, color);
            return;
        }

        let min_off = -((d - 1) / 2);
        let max_off = d / 2;
        let parity = (d - 1) % 2;

        let cx = i64::from(center.x);
        let cy = i64::from(center.y);
        let w = i64::from(self.width());
        let h = i64::from(self.height());

        if cx + max_off < 0 || cx + min_off >= w || cy + max_off < 0 || cy + min_off >= h {
            return;
        }

        let col_start = min_off.max(-cx);
        let col_end = max_off.min(w - 1 - cx);
        let row_start = min_off.max(-cy);
        let row_end = max_off.min(h - 1 - cy);
        let r2 = d * d;

        for dy in row_start..=row_end {
            let uy = 2 * dy - parity;
            let uy2 = uy * uy;
            for dx in col_start..=col_end {
                let ux = 2 * dx - parity;
                if ux * ux + uy2 <= r2
                    && let (Ok(px), Ok(py)) = (i32::try_from(cx + dx), i32::try_from(cy + dy))
                {
                    let _ = self.set_pixel(px, py, color);
                }
            }
        }
    }

    /// Rasterizes a continuous stroke of circular brush stamps from `from` to `to`
    /// using Bresenham's line algorithm so fast pointer moves never leave gaps.
    pub fn draw_line(&mut self, from: Point, to: Point, color: Color, style: StrokeStyle) {
        let size = style.effective_size();
        let pad = i64::from(size) + 2;
        let min_x = -pad;
        let max_x = i64::from(self.width()) - 1 + pad;
        let min_y = -pad;
        let max_y = i64::from(self.height()) - 1 + pad;

        let Some((cx0, cy0, cx1, cy1)) = clip_segment(from, to, min_x, max_x, min_y, max_y) else {
            return;
        };

        let mut x = cx0;
        let mut y = cy0;
        let adx = (cx1 - cx0).abs();
        let ady = -(cy1 - cy0).abs();
        let sx: i64 = if cx0 < cx1 { 1 } else { -1 };
        let sy: i64 = if cy0 < cy1 { 1 } else { -1 };
        let mut err = adx + ady;

        loop {
            if let (Ok(px), Ok(py)) = (i32::try_from(x), i32::try_from(y)) {
                self.draw_brush_stamp(Point::new(px, py), color, size);
            }
            if x == cx1 && y == cy1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= ady {
                if x == cx1 {
                    break;
                }
                err += ady;
                x += sx;
            }
            if e2 <= adx {
                if y == cy1 {
                    break;
                }
                err += adx;
                y += sy;
            }
        }
    }

    /// Draws an axis-aligned rectangle between `start` and `end` (any drag direction).
    /// When `style.filled` is `true`, fills the interior; otherwise strokes the 4 edges
    /// using `style`.
    pub fn draw_rect(&mut self, start: Point, end: Point, color: Color, style: StrokeStyle) {
        let min_x = start.x.min(end.x);
        let max_x = start.x.max(end.x);
        let min_y = start.y.min(end.y);
        let max_y = start.y.max(end.y);

        if style.filled {
            let x0 = i64::from(min_x).max(0);
            let x1 = i64::from(max_x).min(i64::from(self.width()) - 1);
            let y0 = i64::from(min_y).max(0);
            let y1 = i64::from(max_y).min(i64::from(self.height()) - 1);
            if x0 > x1 || y0 > y1 {
                return;
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if let (Ok(px), Ok(py)) = (i32::try_from(x), i32::try_from(y)) {
                        let _ = self.set_pixel(px, py, color);
                    }
                }
            }
            return;
        }

        if min_x == max_x && min_y == max_y {
            self.draw_brush_stamp(start, color, style.effective_size());
            return;
        }

        let top_left = Point::new(min_x, min_y);
        let top_right = Point::new(max_x, min_y);
        let bottom_left = Point::new(min_x, max_y);
        let bottom_right = Point::new(max_x, max_y);

        self.draw_line(top_left, top_right, color, style);
        self.draw_line(bottom_left, bottom_right, color, style);
        self.draw_line(top_left, bottom_left, color, style);
        self.draw_line(top_right, bottom_right, color, style);
    }

    /// Stamps an ellipse perimeter point if it falls within the padded canvas bounds.
    fn stamp_if_near_canvas(&mut self, x: i64, y: i64, color: Color, size: u16) {
        let pad = i64::from(size) + 2;
        if x < -pad
            || x >= i64::from(self.width()) + pad
            || y < -pad
            || y >= i64::from(self.height()) + pad
        {
            return;
        }
        if let (Ok(px), Ok(py)) = (i32::try_from(x), i32::try_from(y)) {
            self.draw_brush_stamp(Point::new(px, py), color, size);
        }
    }

    /// Rasterizes a small/medium ellipse outline using Zingl's integer bounding-box algorithm.
    fn draw_ellipse_outline_zingl(
        &mut self,
        min_x: i64,
        max_x: i64,
        min_y: i64,
        max_y: i64,
        color: Color,
        size: u16,
    ) {
        let mut x0 = min_x;
        let mut x1 = max_x;
        let a = x1 - x0;
        let b = max_y - min_y;
        let b1 = b & 1;

        let mut y0 = min_y + (b + 1) / 2;
        let mut y1 = y0 - b1;

        let a_i = i128::from(a);
        let b_i = i128::from(b);
        let mut dx = 4 * (1 - a_i) * b_i * b_i;
        let mut dy = 4 * (i128::from(b1) + 1) * a_i * a_i;
        let mut err = dx + dy + i128::from(b1) * a_i * a_i;
        let a_sq = 8 * a_i * a_i;
        let b_sq = 8 * b_i * b_i;

        loop {
            self.stamp_if_near_canvas(x1, y0, color, size);
            self.stamp_if_near_canvas(x0, y0, color, size);
            self.stamp_if_near_canvas(x0, y1, color, size);
            self.stamp_if_near_canvas(x1, y1, color, size);

            let e2 = 2 * err;
            if e2 <= dy {
                y0 += 1;
                y1 -= 1;
                dy += a_sq;
                err += dy;
            }
            if e2 >= dx || 2 * err > dy {
                x0 += 1;
                x1 -= 1;
                dx += b_sq;
                err += dx;
            }
            if x0 > x1 {
                break;
            }
        }

        while y0 - y1 < b {
            y0 += 1;
            y1 -= 1;
            self.stamp_if_near_canvas(x0 - 1, y0, color, size);
            self.stamp_if_near_canvas(x1 + 1, y0, color, size);
            self.stamp_if_near_canvas(x0 - 1, y1, color, size);
            self.stamp_if_near_canvas(x1 + 1, y1, color, size);
        }
    }

    /// Rasterizes the visible arc of a very large ellipse outline in bounded `O(W + H)` steps.
    fn draw_ellipse_outline_large(
        &mut self,
        min_x: i64,
        max_x: i64,
        min_y: i64,
        max_y: i64,
        color: Color,
        size: u16,
    ) {
        let pad = i64::from(size) + 2;
        let left_vis = min_x.max(-pad);
        let right_vis = max_x.min(i64::from(self.width()) - 1 + pad);
        let top_vis = min_y.max(-pad);
        let bottom_vis = max_y.min(i64::from(self.height()) - 1 + pad);
        let center_x = min_x + (max_x - min_x) / 2;
        let center_y = min_y + (max_y - min_y) / 2;

        for y in top_vis..=bottom_vis {
            if !point_in_ellipse(center_x, y, min_x, max_x, min_y, max_y) {
                continue;
            }
            let mut lo = min_x;
            let mut hi = center_x;
            while lo < hi {
                let m = lo + (hi - lo) / 2;
                if point_in_ellipse(m, y, min_x, max_x, min_y, max_y) {
                    hi = m;
                } else {
                    lo = m + 1;
                }
            }
            self.stamp_if_near_canvas(lo, y, color, size);

            let mut r_lo = center_x;
            let mut r_hi = max_x;
            while r_lo < r_hi {
                let m = r_lo + (r_hi - r_lo + 1) / 2;
                if point_in_ellipse(m, y, min_x, max_x, min_y, max_y) {
                    r_lo = m;
                } else {
                    r_hi = m - 1;
                }
            }
            self.stamp_if_near_canvas(r_lo, y, color, size);
        }

        for x in left_vis..=right_vis {
            if !point_in_ellipse(x, center_y, min_x, max_x, min_y, max_y) {
                continue;
            }
            let mut lo = min_y;
            let mut hi = center_y;
            while lo < hi {
                let m = lo + (hi - lo) / 2;
                if point_in_ellipse(x, m, min_x, max_x, min_y, max_y) {
                    hi = m;
                } else {
                    lo = m + 1;
                }
            }
            self.stamp_if_near_canvas(x, lo, color, size);

            let mut b_lo = center_y;
            let mut b_hi = max_y;
            while b_lo < b_hi {
                let m = b_lo + (b_hi - b_lo + 1) / 2;
                if point_in_ellipse(x, m, min_x, max_x, min_y, max_y) {
                    b_lo = m;
                } else {
                    b_hi = m - 1;
                }
            }
            self.stamp_if_near_canvas(x, b_lo, color, size);
        }
    }

    /// Draws an ellipse inscribed in the bounding box `[start, end]` (any drag direction).
    /// When `style.filled` is `true`, fills the interior; otherwise strokes the perimeter
    /// using `style`.
    pub fn draw_ellipse(&mut self, start: Point, end: Point, color: Color, style: StrokeStyle) {
        let x_lo = start.x.min(end.x);
        let x_hi = start.x.max(end.x);
        let y_lo = start.y.min(end.y);
        let y_hi = start.y.max(end.y);

        let min_x = i64::from(x_lo);
        let max_x = i64::from(x_hi);
        let min_y = i64::from(y_lo);
        let max_y = i64::from(y_hi);

        let size = style.effective_size();
        let pad = if style.filled { 0 } else { i64::from(size) };
        let w = i64::from(self.width());
        let h = i64::from(self.height());

        if max_x + pad < 0 || min_x - pad >= w || max_y + pad < 0 || min_y - pad >= h {
            return;
        }

        if min_x == max_x && min_y == max_y {
            if style.filled {
                let _ = self.set_pixel(x_lo, y_lo, color);
            } else {
                self.draw_brush_stamp(Point::new(x_lo, y_lo), color, size);
            }
            return;
        }

        if min_x == max_x || min_y == max_y {
            let line_style = if style.filled {
                StrokeStyle::new(1, false)
            } else {
                style
            };
            self.draw_line(
                Point::new(x_lo, y_lo),
                Point::new(x_hi, y_hi),
                color,
                line_style,
            );
            return;
        }

        if style.filled {
            let x0 = min_x.max(0);
            let x1 = max_x.min(w - 1);
            let y0 = min_y.max(0);
            let y1 = max_y.min(h - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if point_in_ellipse(x, y, min_x, max_x, min_y, max_y)
                        && let (Ok(px), Ok(py)) = (i32::try_from(x), i32::try_from(y))
                    {
                        let _ = self.set_pixel(px, py, color);
                    }
                }
            }
            return;
        }

        if max_x - min_x <= ZINGL_MAX_SPAN && max_y - min_y <= ZINGL_MAX_SPAN {
            self.draw_ellipse_outline_zingl(min_x, max_x, min_y, max_y, color, size);
        } else {
            self.draw_ellipse_outline_large(min_x, max_x, min_y, max_y, color, size);
        }
    }

    /// Iterative scanline flood fill starting at `origin`.
    /// Bounds live seed stack growth and deduplicates overflow seeds cleanly.
    /// Returns `true` if any pixels were changed (marks `dirty`), or `false` if
    /// `origin` is out of bounds or already equals `replacement`.
    pub fn flood_fill(&mut self, origin: Point, replacement: Color) -> bool {
        let Some(target) = self.get_pixel(origin.x, origin.y) else {
            return false;
        };
        if target == replacement {
            return false;
        }
        let Ok(w) = i32::try_from(self.width()) else {
            return false;
        };
        let Ok(h) = i32::try_from(self.height()) else {
            return false;
        };
        let (Ok(uw), Ok(uh)) = (
            usize::try_from(self.width()),
            usize::try_from(self.height()),
        ) else {
            return false;
        };

        let mut queue = SeedQueue::new((origin.x, origin.y), uw, uh);
        let mut modified = false;

        while let Some((sx, sy)) = queue.pop(|x, y| self.get_pixel(x, y) == Some(target)) {
            if self.get_pixel(sx, sy) != Some(target) {
                continue;
            }

            let mut lx = sx;
            while lx > 0 && self.get_pixel(lx - 1, sy) == Some(target) {
                lx -= 1;
            }

            let mut rx = sx;
            while rx + 1 < w && self.get_pixel(rx + 1, sy) == Some(target) {
                rx += 1;
            }

            for x in lx..=rx {
                if self.set_pixel(x, sy, replacement) {
                    modified = true;
                }
            }

            if sy > 0 {
                self.push_span_seeds(&mut queue, lx, rx, sy - 1, target);
            }
            if sy + 1 < h {
                self.push_span_seeds(&mut queue, lx, rx, sy + 1, target);
            }
        }

        modified
    }

    /// Pushes one seed per contiguous `target` run across `lx..=rx` on row `y`.
    fn push_span_seeds(&self, queue: &mut SeedQueue, lx: i32, rx: i32, y: i32, target: Color) {
        let mut in_span = false;
        for x in lx..=rx {
            let matches = self.get_pixel(x, y) == Some(target);
            if matches && !in_span {
                queue.push(x, y);
                in_span = true;
            } else if !matches {
                in_span = false;
            }
        }
    }

    /// Reads the color at `point`, returning `None` if out of bounds.
    #[must_use]
    pub fn pick_color(&self, point: Point) -> Option<Color> {
        self.get_pixel(point.x, point.y)
    }

    /// Applies a shape preview (`Line`, `Rect`, `Ellipse`) onto `target`.
    fn apply_preview_shape(
        target: &mut Self,
        tool: Tool,
        start: Point,
        end: Point,
        color: Color,
        style: StrokeStyle,
    ) {
        match tool {
            Tool::Line => target.draw_line(start, end, color, style),
            Tool::Rect => target.draw_rect(start, end, color, style),
            Tool::Ellipse => target.draw_ellipse(start, end, color, style),
            Tool::Pencil
            | Tool::Eraser
            | Tool::Fill
            | Tool::Eyedropper
            | Tool::Select
            | Tool::Text => {}
        }
    }

    /// Returns a cloned canvas with a live shape preview (`Line`, `Rect`, `Ellipse`)
    /// drawn without mutating `self` or `self.is_dirty()`. Other tools return a
    /// plain clone of `self`.
    #[must_use]
    pub fn preview_shape(
        &self,
        tool: Tool,
        start: Point,
        end: Point,
        color: Color,
        style: StrokeStyle,
    ) -> Self {
        let mut preview = self.clone();
        Self::apply_preview_shape(&mut preview, tool, start, end, color, style);
        preview
    }

    /// Writes `self.as_rgba()` into `out`, applying any live shape preview
    /// (`Line`, `Rect`, `Ellipse`) without mutating `self` and reusing `out`'s buffer.
    pub fn copy_rgba_with_preview(
        &self,
        out: &mut Vec<u8>,
        tool: Tool,
        start: Point,
        end: Point,
        color: Color,
        style: StrokeStyle,
    ) {
        if matches!(tool, Tool::Line | Tool::Rect | Tool::Ellipse) {
            self.copy_rgba_with_scratch(out, |preview| {
                Self::apply_preview_shape(preview, tool, start, end, color, style);
            });
        } else {
            out.clear();
            out.extend_from_slice(self.as_rgba());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{StrokeStyle, Tool};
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
        };
        assert_eq!(direct_zero.effective_size(), 1);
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
        assert!(out.is_empty());

        bs.set(-1, 0);
        bs.set(0, -1);
        bs.set(8, 0);
        bs.set(0, 4);
        assert_eq!(bs.remaining, 0);
        assert!(bs.active_words.is_empty());

        bs.set(3, 2);
        bs.set(3, 2);
        bs.set(7, 3);
        assert_eq!(bs.remaining, 2);
        assert_eq!(bs.active_words.len(), 1);

        // Pre-populate stack to MAX_FLOOD_FILL_STACK - 1 to exercise partial word drain.
        out.resize(MAX_FLOOD_FILL_STACK - 1, (0, 0));
        bs.drain_into(&mut out, |_, _| true);
        assert_eq!(out.len(), MAX_FLOOD_FILL_STACK);
        assert_eq!(out.last().copied(), Some((3, 2)));
        assert_eq!(bs.remaining, 1);
        assert_eq!(bs.active_words.len(), 1);

        out.clear();
        bs.drain_into(&mut out, |_, _| true);
        assert_eq!(out, vec![(7, 3)]);
        assert_eq!(bs.remaining, 0);
        assert!(bs.active_words.is_empty());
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
}
