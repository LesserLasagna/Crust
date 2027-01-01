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

impl Tool {
    /// All supported tools in canonical UI order.
    pub const ALL: [Self; 9] = [
        Self::Pencil,
        Self::Eraser,
        Self::Fill,
        Self::Line,
        Self::Rect,
        Self::Ellipse,
        Self::Eyedropper,
        Self::Select,
        Self::Text,
    ];

    /// Returns the lowercase wire name for this tool.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pencil => "pencil",
            Self::Eraser => "eraser",
            Self::Fill => "fill",
            Self::Line => "line",
            Self::Rect => "rect",
            Self::Ellipse => "ellipse",
            Self::Eyedropper => "eyedropper",
            Self::Select => "select",
            Self::Text => "text",
        }
    }

    /// Parses a lowercase wire name into a [`Tool`].
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.as_str() == raw)
    }
}

/// Brush stamp shape for freehand rasterization (`Pencil` and `Eraser`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BrushTip {
    /// Circular brush stamp (`ux*ux + uy*uy <= d*d`).
    #[default]
    Round,
    /// Solid axis-aligned square brush stamp.
    Square,
    /// Hard 1×1 pixel stamp ignoring [`StrokeStyle::size`].
    Pixel1px,
    /// Diamond (Manhattan-norm) brush stamp (`|ux| + |uy| <= d`).
    Diamond,
    /// Circular brush stamp masked to a world-aligned checkerboard (`((x ^ y) & 1) == 0`).
    Dither,
}

impl BrushTip {
    /// All supported brush tip shapes in canonical UI order.
    pub const ALL: [Self; 5] = [
        Self::Round,
        Self::Square,
        Self::Pixel1px,
        Self::Diamond,
        Self::Dither,
    ];

    /// Returns the lowercase wire name (`"round"`, `"square"`, `"pixel_1px"`, `"diamond"`, `"dither"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Round => "round",
            Self::Square => "square",
            Self::Pixel1px => "pixel_1px",
            Self::Diamond => "diamond",
            Self::Dither => "dither",
        }
    }

    /// Parses a lowercase wire name into a [`BrushTip`].
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tip| tip.as_str() == raw)
    }
}

/// Stroke thickness, fill, and brush tip parameters for rasterization tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StrokeStyle {
    /// Brush or outline diameter in pixels (values `< 1` are treated as `1`).
    pub size: u16,
    /// Whether `Rect` and `Ellipse` fill their interiors (`true`) or draw outlines (`false`).
    pub filled: bool,
    /// Brush stamp shape used by freehand stamps and [`Canvas::draw_line`].
    pub tip: BrushTip,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            size: 1,
            filled: false,
            tip: BrushTip::Round,
        }
    }
}

impl StrokeStyle {
    /// Creates a [`StrokeStyle`] with `size` clamped to at least `1` and [`BrushTip::Round`].
    #[must_use]
    pub const fn new(size: u16, filled: bool) -> Self {
        Self {
            size: if size == 0 { 1 } else { size },
            filled,
            tip: BrushTip::Round,
        }
    }

    /// Returns a copy of `self` with `tip` set.
    #[must_use]
    pub const fn with_tip(mut self, tip: BrushTip) -> Self {
        self.tip = tip;
        self
    }

    /// Returns `self.size` clamped to at least `1`.
    #[must_use]
    pub const fn effective_size(self) -> u16 {
        if self.size == 0 { 1 } else { self.size }
    }

    /// Returns the effective brush stamp diameter: `1` for [`BrushTip::Pixel1px`],
    /// otherwise [`Self::effective_size`]. Preserves the stored [`Self::size`].
    #[must_use]
    pub const fn effective_stamp_size(self) -> u16 {
        if matches!(self.tip, BrushTip::Pixel1px) {
            1
        } else {
            self.effective_size()
        }
    }
}

/// Returns inclusive `(min_off, max_off)` pixel offsets around a stamp center for `style`.
#[must_use]
pub const fn brush_stamp_bounds(style: StrokeStyle) -> (i64, i64) {
    let d = style.effective_stamp_size() as i64;
    if d == 1 {
        (0, 0)
    } else {
        (-((d - 1) / 2), d / 2)
    }
}

/// Checks whether stamp offset `(dx, dy)` at world coordinate `(wx, wy)` belongs to `tip`.
/// Consolidates `Dither` world-aligned checkerboard parity and its `Round` disc check.
#[inline]
const fn stamp_contains_offset(
    tip: BrushTip,
    d: i64,
    parity: i64,
    wx: i64,
    wy: i64,
    dx: i64,
    dy: i64,
) -> bool {
    if matches!(tip, BrushTip::Dither) && (((wx ^ wy) & 1) != 0) {
        return false;
    }
    if d == 1 {
        return dx == 0 && dy == 0;
    }
    match tip {
        BrushTip::Pixel1px => dx == 0 && dy == 0,
        BrushTip::Square => true,
        BrushTip::Round | BrushTip::Dither => {
            let ux = 2 * dx - parity;
            let uy = 2 * dy - parity;
            ux * ux + uy * uy <= d * d
        }
        BrushTip::Diamond => {
            let ux = 2 * dx - parity;
            let uy = 2 * dy - parity;
            ux.abs() + uy.abs() <= d
        }
    }
}

/// Derived diameter, parity, and relative offset bounds for a brush stamp.
#[derive(Clone, Copy)]
struct StampMetrics {
    d: i64,
    parity: i64,
    min_off: i64,
    max_off: i64,
}

const fn stamp_metrics(style: StrokeStyle) -> StampMetrics {
    let d = style.effective_stamp_size() as i64;
    let (min_off, max_off) = brush_stamp_bounds(style);
    StampMetrics {
        d,
        parity: (d - 1) % 2,
        min_off,
        max_off,
    }
}

/// Inclusive offset box for a brush stamp clipped to a canvas or unclipped stamp bounds.
#[derive(Clone, Copy)]
struct ClippedStampBox {
    metrics: StampMetrics,
    col_start: i64,
    col_end: i64,
    row_start: i64,
    row_end: i64,
}

/// Computes the clipped stamp offset box on a `width x height` canvas, or `None` if empty.
fn clipped_stamp_box(
    width: u32,
    height: u32,
    center: Point,
    style: StrokeStyle,
) -> Option<ClippedStampBox> {
    let metrics = stamp_metrics(style);
    let cx = i64::from(center.x);
    let cy = i64::from(center.y);
    let w = i64::from(width);
    let h = i64::from(height);
    let col_start = metrics.min_off.max(-cx);
    let col_end = metrics.max_off.min(w - 1 - cx);
    let row_start = metrics.min_off.max(-cy);
    let row_end = metrics.max_off.min(h - 1 - cy);
    (col_start <= col_end && row_start <= row_end).then_some(ClippedStampBox {
        metrics,
        col_start,
        col_end,
        row_start,
        row_end,
    })
}

/// Visits every world coordinate `(wx, wy)` painted by `tip` centered at `center` within `bounds`.
fn for_each_stamp_in_bounds(
    center: Point,
    tip: BrushTip,
    bounds: ClippedStampBox,
    mut visit: impl FnMut(i64, i64),
) {
    let cx = i64::from(center.x);
    let cy = i64::from(center.y);
    for dy in bounds.row_start..=bounds.row_end {
        let wy = cy + dy;
        for dx in bounds.col_start..=bounds.col_end {
            let wx = cx + dx;
            if stamp_contains_offset(tip, bounds.metrics.d, bounds.metrics.parity, wx, wy, dx, dy) {
                visit(wx, wy);
            }
        }
    }
}

/// Visits every raw (unclipped) pixel coordinate painted by `style` centered at `center`.
/// Shares the exact stamp traversal used by [`Canvas::draw_brush_stamp_styled`].
pub fn for_each_brush_stamp_pixel(center: Point, style: StrokeStyle, mut visit: impl FnMut(Point)) {
    let metrics = stamp_metrics(style);
    let bounds = ClippedStampBox {
        metrics,
        col_start: metrics.min_off,
        col_end: metrics.max_off,
        row_start: metrics.min_off,
        row_end: metrics.max_off,
    };
    let cx = i64::from(center.x);
    let cy = i64::from(center.y);
    for_each_stamp_in_bounds(center, style.tip, bounds, |wx, wy| {
        let px = center.x.wrapping_add(i32::try_from(wx - cx).unwrap_or(0));
        let py = center.y.wrapping_add(i32::try_from(wy - cy).unwrap_or(0));
        visit(Point::new(px, py));
    });
}

/// Maps inclusive coordinate interval `[lo..=hi]` into non-negative offsets from `start` along `dir`.
const fn directional_offset_bounds(start: i128, dir: i128, lo: i128, hi: i128) -> (i128, i128) {
    if dir > 0 {
        (lo - start, hi - start)
    } else {
        (start - hi, start - lo)
    }
}

/// Intersects `[k_start..=k_end]` with `[lo..=hi]` and returns whether the result is non-empty.
fn intersect_step_range(k_start: &mut i128, k_end: &mut i128, lo: i128, hi: i128) -> bool {
    *k_start = (*k_start).max(lo);
    *k_end = (*k_end).min(hi);
    *k_start <= *k_end
}

/// Clamps `[k_start..=k_end]` to steps where `start + dir * k` lies in `[lo..=hi]`.
fn clamp_major_steps(
    k_start: &mut i128,
    k_end: &mut i128,
    start: i128,
    dir: i128,
    lo: i128,
    hi: i128,
) -> bool {
    let (step_lo, step_hi) = directional_offset_bounds(start, dir, lo, hi);
    intersect_step_range(k_start, k_end, step_lo, step_hi)
}

/// Clamps `[k_start..=k_end]` to steps where minor offset `m(k) = floor((2*k*a_min + a_maj) / (2*a_maj))`
/// places `start + dir * m(k)` inside `[lo..=hi]`.
#[expect(
    clippy::too_many_arguments,
    reason = "exact O(1) Bresenham minor-axis step clipping needs endpoints, axis spans, and bounds"
)]
fn clamp_minor_steps(
    k_start: &mut i128,
    k_end: &mut i128,
    start: i128,
    dir: i128,
    a_maj: i128,
    a_min: i128,
    lo: i128,
    hi: i128,
) -> bool {
    let (raw_lo, raw_hi) = directional_offset_bounds(start, dir, lo, hi);
    let m0 = raw_lo.max(0);
    let m1 = raw_hi.min(a_min);
    if m0 > m1 {
        return false;
    }
    if a_min == 0 {
        return *k_start <= *k_end;
    }
    let den = 2 * a_min;
    let lo_num = 2 * m0 * a_maj - a_maj;
    let hi_num = 2 * (m1 + 1) * a_maj - a_maj - 1;
    let k_lo = (lo_num + den - 1).div_euclid(den);
    let k_hi = hi_num.div_euclid(den);
    intersect_step_range(k_start, k_end, k_lo, k_hi)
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

/// Returns whether a brush stamp with `style` centered at `center` paints at least
/// one pixel on a `width x height` canvas.
/// Matches [`Canvas::draw_brush_stamp_styled`] pixel-for-pixel in `O(1)`.
fn stamp_touches_canvas(width: u32, height: u32, center: Point, style: StrokeStyle) -> bool {
    let Some(b) = clipped_stamp_box(width, height, center, style) else {
        return false;
    };
    let cx = i64::from(center.x);
    let cy = i64::from(center.y);
    let dx = 0_i64.clamp(b.col_start, b.col_end);
    let dy = 0_i64.clamp(b.row_start, b.row_end);
    if stamp_contains_offset(
        style.tip,
        b.metrics.d,
        b.metrics.parity,
        cx + dx,
        cy + dy,
        dx,
        dy,
    ) {
        return true;
    }
    if !matches!(style.tip, BrushTip::Dither) || b.metrics.d == 1 {
        return false;
    }
    // Because `(dx, dy)` minimizes `ux^2` and `uy^2` over the clipped box, if it fails
    // `Dither`, either it is outside the disc (so every in-box neighbor also fails) or it
    // had odd parity (so any in-box axis neighbor inside the disc has even parity).
    for (nx, ny) in [(dx - 1, dy), (dx + 1, dy), (dx, dy - 1), (dx, dy + 1)] {
        if b.col_start <= nx
            && nx <= b.col_end
            && b.row_start <= ny
            && ny <= b.row_end
            && stamp_contains_offset(
                style.tip,
                b.metrics.d,
                b.metrics.parity,
                cx + nx,
                cy + ny,
                nx,
                ny,
            )
        {
            return true;
        }
    }
    false
}

/// Walks the clipped integer Bresenham points between `from` and `to` for a brush
/// stamp of diameter `size.max(1)`, preserving the unclipped segment's exact phase
/// via `O(1)` `i128` major-axis step clipping.
fn for_each_line_point(
    width: u32,
    height: u32,
    from: Point,
    to: Point,
    size: u16,
    mut visit: impl FnMut(Point) -> ControlFlow<()>,
) -> ControlFlow<()> {
    let pad = i128::from(size) + 2;
    let min_x = -pad;
    let max_x = i128::from(width) - 1 + pad;
    let min_y = -pad;
    let max_y = i128::from(height) - 1 + pad;

    let x0 = i128::from(from.x);
    let y0 = i128::from(from.y);
    let x1 = i128::from(to.x);
    let y1 = i128::from(to.y);
    let adx = (x1 - x0).abs();
    let ady = (y1 - y0).abs();
    let sx: i128 = if x0 < x1 { 1 } else { -1 };
    let sy: i128 = if y0 < y1 { 1 } else { -1 };

    let major_x = adx >= ady;
    let (a_maj, a_min, maj0, s_maj, maj_lo, maj_hi, min0, s_min, min_lo, min_hi) = if major_x {
        (adx, ady, x0, sx, min_x, max_x, y0, sy, min_y, max_y)
    } else {
        (ady, adx, y0, sy, min_y, max_y, x0, sx, min_x, max_x)
    };
    if a_maj == 0 {
        if min_x <= x0 && x0 <= max_x && min_y <= y0 && y0 <= max_y {
            visit(from)?;
        }
        return ControlFlow::Continue(());
    }

    let mut k_start: i128 = 0;
    let mut k_end: i128 = a_maj;
    if !clamp_major_steps(&mut k_start, &mut k_end, maj0, s_maj, maj_lo, maj_hi)
        || !clamp_minor_steps(
            &mut k_start,
            &mut k_end,
            min0,
            s_min,
            a_maj,
            a_min,
            min_lo,
            min_hi,
        )
    {
        return ControlFlow::Continue(());
    }

    let den = 2 * a_maj;
    let step_num = 2 * k_start * a_min + a_maj;
    let m_start = step_num.div_euclid(den);
    let mut rem = step_num.rem_euclid(den);
    let inc = 2 * a_min;
    let mut maj = maj0 + s_maj * k_start;
    let mut min_c = min0 + s_min * m_start;

    for _ in k_start..=k_end {
        let (wx, wy) = if major_x { (maj, min_c) } else { (min_c, maj) };
        if let (Ok(px), Ok(py)) = (i32::try_from(wx), i32::try_from(wy)) {
            visit(Point::new(px, py))?;
        }
        maj += s_maj;
        rem += inc;
        if rem >= den {
            rem -= den;
            min_c += s_min;
        }
    }
    ControlFlow::Continue(())
}

impl Canvas {
    /// Returns whether a brush stroke from `from` to `to` with `style`
    /// paints at least one pixel on this canvas.
    #[must_use]
    pub fn stroke_reaches_canvas(&self, from: Point, to: Point, style: StrokeStyle) -> bool {
        let size = style.effective_stamp_size();
        if from == to {
            return stamp_touches_canvas(self.width(), self.height(), from, style);
        }

        for_each_line_point(self.width(), self.height(), from, to, size, |point| {
            if stamp_touches_canvas(self.width(), self.height(), point, style) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .is_break()
    }

    /// Rasterizes a circular brush stamp of diameter `size.max(1)` centered at `center`.
    pub fn draw_brush_stamp(&mut self, center: Point, color: Color, size: u16) {
        self.draw_brush_stamp_styled(center, color, StrokeStyle::new(size, false));
    }

    /// Rasterizes a brush stamp using `style`'s [`BrushTip`] and effective stamp diameter
    /// centered at `center`, clipping cleanly to canvas bounds.
    pub fn draw_brush_stamp_styled(&mut self, center: Point, color: Color, style: StrokeStyle) {
        let Some(b) = clipped_stamp_box(self.width(), self.height(), center, style) else {
            return;
        };
        for_each_stamp_in_bounds(center, style.tip, b, |wx, wy| {
            if let (Ok(px), Ok(py)) = (i32::try_from(wx), i32::try_from(wy)) {
                let _ = self.set_pixel(px, py, color);
            }
        });
    }

    /// Rasterizes a continuous stroke of brush stamps from `from` to `to`
    /// using Bresenham's line algorithm so fast pointer moves never leave gaps.
    pub fn draw_line(&mut self, from: Point, to: Point, color: Color, style: StrokeStyle) {
        let size = style.effective_stamp_size();
        let _ = for_each_line_point(self.width(), self.height(), from, to, size, |point| {
            self.draw_brush_stamp_styled(point, color, style);
            ControlFlow::Continue(())
        });
    }

    /// Draws an axis-aligned rectangle between `start` and `end` (any drag direction).
    /// When `style.filled` is `true`, fills the interior; otherwise strokes the 4 edges
    /// using circular brush stamps of diameter `style.effective_size()`.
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

        let outline = StrokeStyle::new(style.effective_size(), false);
        if min_x == max_x && min_y == max_y {
            self.draw_brush_stamp(start, color, outline.size);
            return;
        }

        let top_left = Point::new(min_x, min_y);
        let top_right = Point::new(max_x, min_y);
        let bottom_left = Point::new(min_x, max_y);
        let bottom_right = Point::new(max_x, max_y);

        self.draw_line(top_left, top_right, color, outline);
        self.draw_line(bottom_left, bottom_right, color, outline);
        self.draw_line(top_left, bottom_left, color, outline);
        self.draw_line(top_right, bottom_right, color, outline);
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
    /// using circular brush stamps of diameter `style.effective_size()`.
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
                StrokeStyle::new(size, false)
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

    /// Returns a cloned canvas with a live shape preview (`Line`, `Rect`, `Ellipse`)
    /// drawn without mutating `self` or `self.is_dirty()`.
    #[must_use]
    pub fn preview_shape(
        &self,
        kind: crate::ops::ShapeKind,
        start: Point,
        end: Point,
        color: Color,
        style: StrokeStyle,
    ) -> Self {
        let mut preview = self.clone();
        preview.draw_shape(crate::ops::ShapeParams::single_color(
            kind, start, end, color, style,
        ));
        preview
    }

    /// Writes `self.as_rgba()` into `out`, applying a live shape preview
    /// (`Line`, `Rect`, `Ellipse`) without mutating `self` and reusing `out`'s buffer.
    pub fn copy_rgba_with_preview(
        &self,
        out: &mut Vec<u8>,
        kind: crate::ops::ShapeKind,
        start: Point,
        end: Point,
        color: Color,
        style: StrokeStyle,
    ) {
        self.copy_rgba_with_scratch(out, |preview| {
            preview.draw_shape(crate::ops::ShapeParams::single_color(
                kind, start, end, color, style,
            ));
        });
    }
}

#[cfg(test)]
mod tests;
