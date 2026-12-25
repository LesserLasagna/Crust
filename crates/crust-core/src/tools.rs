//! Drawing tools, stroke styling, and headless rasterization routines on [`Canvas`].

use std::ops::ControlFlow;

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
}

impl SeedBitset {
    fn new(width: usize, height: usize) -> Self {
        let words = width.saturating_mul(height).div_ceil(64);
        Self {
            bits: vec![0; words],
            active_words: Vec::new(),
            width,
            height,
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

/// Returns whether a circular brush stamp of diameter `size.max(1)` centered at
/// `center` paints at least one pixel on a `width x height` canvas.
/// Matches [`Canvas::draw_brush_stamp`] pixel-for-pixel in `O(1)`.
fn stamp_touches_canvas(width: u32, height: u32, center: Point, size: u16) -> bool {
    let d = i64::from(size.max(1));
    let cx = i64::from(center.x);
    let cy = i64::from(center.y);
    let w = i64::from(width);
    let h = i64::from(height);
    if d == 1 {
        return 0 <= cx && cx < w && 0 <= cy && cy < h;
    }

    let min_off = -((d - 1) / 2);
    let max_off = d / 2;
    let parity = (d - 1) % 2;

    let col_start = min_off.max(-cx);
    let col_end = max_off.min(w - 1 - cx);
    let row_start = min_off.max(-cy);
    let row_end = max_off.min(h - 1 - cy);
    if col_start > col_end || row_start > row_end {
        return false;
    }

    let dx = 0_i64.clamp(col_start, col_end);
    let dy = 0_i64.clamp(row_start, row_end);
    let ux = 2 * dx - parity;
    let uy = 2 * dy - parity;
    ux * ux + uy * uy <= d * d
}

/// Walks the clipped integer Bresenham points between `from` and `to` for a brush
/// stamp of diameter `size.max(1)`, stopping early when `visit` returns `Break`.
fn for_each_line_point(
    width: u32,
    height: u32,
    from: Point,
    to: Point,
    size: u16,
    mut visit: impl FnMut(Point) -> ControlFlow<()>,
) -> ControlFlow<()> {
    let pad = i64::from(size) + 2;
    let min_x = -pad;
    let max_x = i64::from(width) - 1 + pad;
    let min_y = -pad;
    let max_y = i64::from(height) - 1 + pad;

    let Some((cx0, cy0, cx1, cy1)) = clip_segment(from, to, min_x, max_x, min_y, max_y) else {
        return ControlFlow::Continue(());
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
            visit(Point::new(px, py))?;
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
    ControlFlow::Continue(())
}

impl Canvas {
    /// Returns whether a circular brush stroke from `from` to `to` with `style`
    /// paints at least one pixel on this canvas.
    #[must_use]
    pub fn stroke_reaches_canvas(&self, from: Point, to: Point, style: StrokeStyle) -> bool {
        let size = style.effective_size();
        if from == to {
            return stamp_touches_canvas(self.width(), self.height(), from, size);
        }

        let d = i64::from(size);
        let min_off = -((d - 1) / 2);
        let max_off = d / 2;
        let w = i64::from(self.width());
        let h = i64::from(self.height());
        if clip_segment(
            from,
            to,
            -max_off - 1,
            w - min_off,
            -max_off - 1,
            h - min_off,
        )
        .is_none()
        {
            return false;
        }

        for_each_line_point(self.width(), self.height(), from, to, size, |point| {
            if stamp_touches_canvas(self.width(), self.height(), point, size) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .is_break()
    }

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
        let _ = for_each_line_point(self.width(), self.height(), from, to, size, |point| {
            self.draw_brush_stamp(point, color, size);
            ControlFlow::Continue(())
        });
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
mod tests;
