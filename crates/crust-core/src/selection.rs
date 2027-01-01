//! Rectangular selection geometry, detached pixel patches, and region operations on [`Canvas`].

use crate::canvas::{Canvas, CanvasError, Point};
use crate::color::Color;

/// Non-empty axis-aligned pixel rectangle (`width >= 1`, `height >= 1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SelectionRect {
    /// Leftmost column in pixels (`0`-indexed).
    pub x: u32,
    /// Topmost row in pixels (`0`-indexed).
    pub y: u32,
    /// Width in pixels (always `>= 1`).
    pub width: u32,
    /// Height in pixels (always `>= 1`).
    pub height: u32,
}

impl SelectionRect {
    /// Creates a [`SelectionRect`] when `width > 0` and `height > 0`, returning `None` otherwise.
    #[must_use]
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        Some(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// Normalizes `(start, end)` across any drag direction, intersects with
    /// `[0, canvas_w) x [0, canvas_h)`, and returns `None` when the intersection is empty.
    #[must_use]
    pub fn from_points_clamped(
        start: Point,
        end: Point,
        canvas_w: u32,
        canvas_h: u32,
    ) -> Option<Self> {
        if canvas_w == 0 || canvas_h == 0 {
            return None;
        }
        let min_x = i64::from(start.x).min(i64::from(end.x));
        let max_x = i64::from(start.x).max(i64::from(end.x));
        let min_y = i64::from(start.y).min(i64::from(end.y));
        let max_y = i64::from(start.y).max(i64::from(end.y));

        let x0 = min_x.max(0);
        let x1 = max_x.min(i64::from(canvas_w) - 1);
        let y0 = min_y.max(0);
        let y1 = max_y.min(i64::from(canvas_h) - 1);

        if x0 > x1 || y0 > y1 {
            return None;
        }

        let x = u32::try_from(x0).ok()?;
        let y = u32::try_from(y0).ok()?;
        let width = u32::try_from(x1 - x0 + 1).ok()?;
        let height = u32::try_from(y1 - y0 + 1).ok()?;
        Self::new(x, y, width, height)
    }

    /// Returns `true` when `point` lies inside `[x, x + width) x [y, y + height)`.
    #[must_use]
    pub fn contains(&self, point: Point) -> bool {
        let px = i64::from(point.x);
        let py = i64::from(point.y);
        let x0 = i64::from(self.x);
        let y0 = i64::from(self.y);
        let x1 = x0 + i64::from(self.width);
        let y1 = y0 + i64::from(self.height);
        px >= x0 && px < x1 && py >= y0 && py < y1
    }

    /// Intersects this rectangle with `[0, canvas_w) x [0, canvas_h)`.
    #[must_use]
    pub fn clamp_to_canvas(&self, canvas_w: u32, canvas_h: u32) -> Option<Self> {
        if canvas_w == 0 || canvas_h == 0 {
            return None;
        }
        let x0 = i64::from(self.x);
        let y0 = i64::from(self.y);
        let x1 = (x0 + i64::from(self.width)).min(i64::from(canvas_w));
        let y1 = (y0 + i64::from(self.height)).min(i64::from(canvas_h));
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        let width = u32::try_from(x1 - x0).ok()?;
        let height = u32::try_from(y1 - y0).ok()?;
        Self::new(self.x, self.y, width, height)
    }
}

/// Projected canvas dimensions and clamped intersection bounds for placing a patch of
/// `patch_w x patch_h` onto a canvas of `canvas_w x canvas_h` at `origin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacementGeometry {
    /// Projected canvas width (`canvas_w.max(patch_w)`).
    pub projected_width: u32,
    /// Projected canvas height (`canvas_h.max(patch_h)`).
    pub projected_height: u32,
    /// Clamped intersection rectangle on the projected canvas.
    pub bounds: SelectionRect,
    /// Whether the projected dimensions exceed the current canvas dimensions.
    pub needs_expand: bool,
}

/// Computes projected dimensions and clamped intersection bounds for placing a patch
/// of size `patch_w x patch_h` at `origin` onto a canvas of size `canvas_w x canvas_h`.
///
/// # Errors
/// Returns a descriptive error string if patch dimensions overflow `i32` coordinates or
/// if the placed rectangle does not intersect the projected canvas.
pub fn compute_placement_geometry(
    canvas_w: u32,
    canvas_h: u32,
    patch_w: u32,
    patch_h: u32,
    origin: Point,
) -> Result<PlacementGeometry, &'static str> {
    let projected_width = canvas_w.max(patch_w);
    let projected_height = canvas_h.max(patch_h);
    let Ok(pw) = i32::try_from(patch_w) else {
        return Err("image width overflows coordinate bounds");
    };
    let Ok(ph) = i32::try_from(patch_h) else {
        return Err("image height overflows coordinate bounds");
    };
    let bounds = SelectionRect::from_points_clamped(
        origin,
        Point::new(
            origin.x.saturating_add(pw.saturating_sub(1)),
            origin.y.saturating_add(ph.saturating_sub(1)),
        ),
        projected_width,
        projected_height,
    )
    .ok_or("selection does not intersect the canvas")?;
    let needs_expand = patch_w > canvas_w || patch_h > canvas_h;
    Ok(PlacementGeometry {
        projected_width,
        projected_height,
        bounds,
        needs_expand,
    })
}

/// Detached tightly-packed RGBA8 pixel patch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionBuffer {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl SelectionBuffer {
    /// Constructs a [`SelectionBuffer`] from a tightly-packed RGBA8 buffer.
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`], [`CanvasError::DimensionsOverflow`], or
    /// [`CanvasError::BufferLengthMismatch`] if `pixels.len() != width * height * 4`.
    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, CanvasError> {
        Canvas::validate_rgba(width, height, pixels.len())?;
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// Returns the patch width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Returns the patch height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Returns the tightly-packed RGBA8 pixel bytes in row-major top-to-bottom order.
    #[must_use]
    pub fn as_rgba(&self) -> &[u8] {
        &self.pixels
    }

    /// Replaces the patch dimensions and pixel buffer.
    pub(crate) fn replace_rgba(&mut self, width: u32, height: u32, pixels: Vec<u8>) {
        self.width = width;
        self.height = height;
        self.pixels = pixels;
    }

    /// Reads the pixel color at `(x, y)` inside the patch, or `None` if out of bounds.
    #[must_use]
    pub fn get_pixel(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let row = usize::try_from(y)
            .ok()?
            .checked_mul(usize::try_from(self.width).ok()?)?;
        let idx = row.checked_add(usize::try_from(x).ok()?)?.checked_mul(4)?;
        let end = idx.checked_add(4)?;
        let bytes: [u8; 4] = self.pixels.get(idx..end)?.try_into().ok()?;
        Some(Color::from_rgba_bytes(bytes))
    }

    /// Returns `true` if any pixel in the patch has alpha `< 255`.
    #[must_use]
    pub fn has_transparency(&self) -> bool {
        self.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|&[_, _, _, a]| a < 255)
    }

    /// Returns a new [`SelectionBuffer`] resampled to `new_width x new_height` using
    /// nearest-neighbor integer floor mapping (`src = dst * old / new`).
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`] or [`CanvasError::DimensionsOverflow`]
    /// if `new_width` or `new_height` is zero, exceeds [`crate::io::MAX_PNG_DIMENSION`]
    /// per side, or exceeds the RGBA8 canvas budget.
    pub fn resize_stretch(&self, new_width: u32, new_height: u32) -> Result<Self, CanvasError> {
        Canvas::validate_dimensions(new_width, new_height)?;
        if new_width == self.width && new_height == self.height {
            return Ok(self.clone());
        }
        let pixels = Canvas::stretch_rgba_pixels(
            &self.pixels,
            self.width,
            self.height,
            new_width,
            new_height,
        )?;
        Self::from_rgba(new_width, new_height, pixels)
    }
}

/// Iterates clipped row slices `(dst_slice, src_slice)` for `patch` at `top_left` inside
/// `dst` (`dst_w x dst_h`). Returns `false` if dimensions/bounds are invalid or empty.
fn for_each_clipped_patch_row(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    top_left: Point,
    patch: &SelectionBuffer,
    mut on_row: impl FnMut(&mut [u8], &[u8]),
) -> bool {
    let Ok(expected) = Canvas::checked_byte_len(dst_w, dst_h) else {
        return false;
    };
    if dst.len() != expected {
        return false;
    }

    let origin_x = i64::from(top_left.x);
    let origin_y = i64::from(top_left.y);
    let left = origin_x.max(0);
    let top = origin_y.max(0);
    let right = (origin_x + i64::from(patch.width())).min(i64::from(dst_w));
    let bottom = (origin_y + i64::from(patch.height())).min(i64::from(dst_h));

    if left >= right || top >= bottom {
        return false;
    }

    let Some(copy_bytes) = usize::try_from(right - left)
        .ok()
        .and_then(|px| px.checked_mul(4))
    else {
        return false;
    };
    let Some(dst_stride) = usize::try_from(dst_w).ok().and_then(|w| w.checked_mul(4)) else {
        return false;
    };
    let Some(src_stride) = usize::try_from(patch.width())
        .ok()
        .and_then(|w| w.checked_mul(4))
    else {
        return false;
    };
    let Some(dst_x_bytes) = usize::try_from(left).ok().and_then(|x| x.checked_mul(4)) else {
        return false;
    };
    let Some(src_x_bytes) = usize::try_from(left - origin_x)
        .ok()
        .and_then(|x| x.checked_mul(4))
    else {
        return false;
    };

    for y in top..bottom {
        let Ok(dst_y) = usize::try_from(y) else {
            return false;
        };
        let Ok(src_y) = usize::try_from(y - origin_y) else {
            return false;
        };
        let Some(dst_start) = dst_y
            .checked_mul(dst_stride)
            .and_then(|r| r.checked_add(dst_x_bytes))
        else {
            return false;
        };
        let Some(dst_end) = dst_start.checked_add(copy_bytes) else {
            return false;
        };
        let Some(src_start) = src_y
            .checked_mul(src_stride)
            .and_then(|r| r.checked_add(src_x_bytes))
        else {
            return false;
        };
        let Some(src_end) = src_start.checked_add(copy_bytes) else {
            return false;
        };

        if let (Some(src_slice), Some(dst_slice)) = (
            patch.as_rgba().get(src_start..src_end),
            dst.get_mut(dst_start..dst_end),
        ) {
            on_row(dst_slice, src_slice);
        }
    }

    true
}

/// Blits `patch` at `top_left` into `dst` (size `dst_w x dst_h`) with bounds clipping.
/// Returns `true` if at least one pixel fell within `dst` bounds.
fn blit_rgba_clipped(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    top_left: Point,
    patch: &SelectionBuffer,
) -> bool {
    for_each_clipped_patch_row(
        dst,
        dst_w,
        dst_h,
        top_left,
        patch,
        |dst_slice, src_slice| {
            dst_slice.copy_from_slice(src_slice);
        },
    )
}

#[inline]
fn blend_channel(src_c: u8, dst_c: u8, src_a: u32, dst_a: u32, inv_a: u32, denom: u32) -> u8 {
    let num = u32::from(src_c) * src_a * 255 + u32::from(dst_c) * dst_a * inv_a + denom / 2;
    u8::try_from((num / denom).min(255)).unwrap_or(255)
}

/// Blends a single unpremultiplied RGBA8 source pixel over `dst` using integer
/// Porter-Duff `source-over` compositing. Returns `true` when `src[3] > 0`.
#[inline]
fn blend_source_over(dst: &mut [u8; 4], src: [u8; 4]) -> bool {
    let [sr, sg, sb, sa] = src;
    let src_a = u32::from(sa);
    if src_a == 0 {
        return false;
    }
    if src_a == 255 {
        *dst = src;
        return true;
    }

    let [dr, dg, db, da] = *dst;
    let dst_a = u32::from(da);
    if dst_a == 0 {
        *dst = src;
        return true;
    }

    let inv_a = 255 - src_a;
    let out_a = src_a + (dst_a * inv_a + 127) / 255;
    let denom = src_a * 255 + dst_a * inv_a;
    if denom == 0 {
        *dst = [0, 0, 0, 0];
        return true;
    }

    *dst = [
        blend_channel(sr, dr, src_a, dst_a, inv_a, denom),
        blend_channel(sg, dg, src_a, dst_a, inv_a, denom),
        blend_channel(sb, db, src_a, dst_a, inv_a, denom),
        u8::try_from(out_a.min(255)).unwrap_or(255),
    ];
    true
}

/// Alpha-composites `patch` at `top_left` into `dst` (size `dst_w x dst_h`) with bounds clipping.
/// Returns `true` if at least one in-bounds pixel had `src_a > 0`.
fn composite_rgba_clipped(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    top_left: Point,
    patch: &SelectionBuffer,
) -> bool {
    let mut wrote_any = false;
    let _ = for_each_clipped_patch_row(
        dst,
        dst_w,
        dst_h,
        top_left,
        patch,
        |dst_slice, src_slice| {
            for (dst_px, src_px) in dst_slice
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(src_slice.as_chunks::<4>().0.iter())
            {
                if blend_source_over(dst_px, *src_px) {
                    wrote_any = true;
                }
            }
        },
    );
    wrote_any
}

impl Canvas {
    /// Copies the entire canvas into a detached [`SelectionBuffer`].
    /// Returns `None` if canvas dimensions or byte size exceed bounds.
    #[must_use]
    pub fn to_selection_buffer(&self) -> Option<SelectionBuffer> {
        let full = SelectionRect::new(0, 0, self.width(), self.height())?;
        self.copy_region(full)
    }

    /// Copies the pixels inside `rect` into a detached [`SelectionBuffer`].
    /// Returns `None` if `rect` extends beyond the canvas dimensions.
    #[must_use]
    pub fn copy_region(&self, rect: SelectionRect) -> Option<SelectionBuffer> {
        let x_end = i64::from(rect.x) + i64::from(rect.width);
        let y_end = i64::from(rect.y) + i64::from(rect.height);
        if x_end > i64::from(self.width()) || y_end > i64::from(self.height()) {
            return None;
        }

        if rect.x == 0 && rect.y == 0 && rect.width == self.width() && rect.height == self.height()
        {
            return SelectionBuffer::from_rgba(rect.width, rect.height, self.as_rgba().to_vec())
                .ok();
        }

        let byte_len = Self::checked_byte_len(rect.width, rect.height).ok()?;
        let mut pixels = vec![0_u8; byte_len];

        let src_stride = usize::try_from(self.width()).ok()?.checked_mul(4)?;
        let dst_stride = usize::try_from(rect.width).ok()?.checked_mul(4)?;
        let x_bytes = usize::try_from(rect.x).ok()?.checked_mul(4)?;
        let start_row = usize::try_from(rect.y).ok()?;
        let rows = usize::try_from(rect.height).ok()?;

        for row in 0..rows {
            let src_start = start_row
                .checked_add(row)?
                .checked_mul(src_stride)?
                .checked_add(x_bytes)?;
            let src_end = src_start.checked_add(dst_stride)?;
            let dst_start = row.checked_mul(dst_stride)?;
            let dst_end = dst_start.checked_add(dst_stride)?;

            let src = self.as_rgba().get(src_start..src_end)?;
            let dst = pixels.get_mut(dst_start..dst_end)?;
            dst.copy_from_slice(src);
        }

        SelectionBuffer::from_rgba(rect.width, rect.height, pixels).ok()
    }

    /// Fills the clamped intersection of `rect` and the canvas with `fill`.
    /// Returns `true` and marks `dirty` if any pixels were covered; otherwise returns `false`.
    pub fn clear_region(&mut self, rect: SelectionRect, fill: Color) -> bool {
        let Some(clamped) = rect.clamp_to_canvas(self.width(), self.height()) else {
            return false;
        };
        let x0 = i64::from(clamped.x);
        let y0 = i64::from(clamped.y);
        self.fill_clipped_rect(
            x0,
            y0,
            x0 + i64::from(clamped.width),
            y0 + i64::from(clamped.height),
            fill,
        )
    }

    /// Blits `patch` onto the canvas with top-left corner at `top_left`, clipping safely
    /// against canvas bounds. Marks `dirty` and returns `true` when at least one pixel
    /// falls inside the canvas.
    pub fn blit_region(&mut self, top_left: Point, patch: &SelectionBuffer) -> bool {
        let w = self.width();
        let h = self.height();
        let changed = blit_rgba_clipped(self.pixels_mut(), w, h, top_left, patch);
        if changed {
            self.mark_dirty();
        }
        changed
    }

    /// Alpha-composites `patch` onto the canvas at `top_left` using Porter-Duff `source-over`
    /// blending with bounds clipping. Marks `dirty` and returns `true` when at least one
    /// in-bounds pixel has non-zero source alpha.
    pub fn composite_region(&mut self, top_left: Point, patch: &SelectionBuffer) -> bool {
        let w = self.width();
        let h = self.height();
        let changed = composite_rgba_clipped(self.pixels_mut(), w, h, top_left, patch);
        if changed {
            self.mark_dirty();
        }
        changed
    }

    /// Crops the canvas to the clamped intersection of `rect` and the current canvas bounds,
    /// preserving those pixels and marking the canvas `dirty`.
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`] if `rect` does not intersect the canvas, or
    /// [`CanvasError::DimensionsOverflow`] if buffer size calculations overflow.
    pub fn crop(&mut self, rect: SelectionRect) -> Result<(), CanvasError> {
        let clamped = rect.clamp_to_canvas(self.width(), self.height()).ok_or(
            CanvasError::ZeroDimension {
                width: 0,
                height: 0,
            },
        )?;
        let patch = self
            .copy_region(clamped)
            .ok_or(CanvasError::DimensionsOverflow {
                width: clamped.width,
                height: clamped.height,
            })?;
        self.replace_rgba(patch.width, patch.height, patch.pixels);
        Ok(())
    }

    /// Copies `self.as_rgba()` into `out` and composites `patch` at `top_left` without
    /// mutating `self` or `self.is_dirty()`.
    pub fn copy_rgba_with_selection_preview(
        &self,
        out: &mut Vec<u8>,
        top_left: Point,
        patch: &SelectionBuffer,
    ) {
        out.clear();
        out.extend_from_slice(self.as_rgba());
        let _ = blit_rgba_clipped(out, self.width(), self.height(), top_left, patch);
    }

    /// Copies `self.as_rgba()` into `out` and alpha-composites `patch` at `top_left`
    /// using Porter-Duff `source-over` blending without mutating `self` or `self.is_dirty()`.
    pub fn copy_rgba_with_composite_preview(
        &self,
        out: &mut Vec<u8>,
        top_left: Point,
        patch: &SelectionBuffer,
    ) {
        out.clear();
        out.extend_from_slice(self.as_rgba());
        let _ = composite_rgba_clipped(out, self.width(), self.height(), top_left, patch);
    }
}

#[cfg(test)]
mod tests {
    use super::{SelectionBuffer, SelectionRect};
    use crate::canvas::{Canvas, CanvasError, Point};
    use crate::color::Color;

    #[test]
    fn selection_rect_new_normalize_clamp_and_contains() {
        assert_eq!(SelectionRect::new(0, 0, 0, 5), None);
        assert_eq!(SelectionRect::new(0, 0, 5, 0), None);
        assert_eq!(
            SelectionRect::from_points_clamped(Point::new(0, 0), Point::new(0, 0), 0, 10),
            None
        );

        // Spec scenario: reverse drag (40, 50) -> (10, 20) on 100x80
        let rect =
            SelectionRect::from_points_clamped(Point::new(40, 50), Point::new(10, 20), 100, 80)
                .unwrap();
        assert_eq!(
            rect,
            SelectionRect {
                x: 10,
                y: 20,
                width: 31,
                height: 31
            }
        );
        assert!(rect.contains(Point::new(10, 20)));
        assert!(rect.contains(Point::new(40, 50)));
        assert!(!rect.contains(Point::new(9, 20)));
        assert!(!rect.contains(Point::new(41, 50)));
        assert!(!rect.contains(Point::new(40, 51)));

        // Partial out-of-bounds clamping
        let clamped =
            SelectionRect::from_points_clamped(Point::new(-5, -10), Point::new(4, 3), 10, 10)
                .unwrap();
        assert_eq!(
            clamped,
            SelectionRect {
                x: 0,
                y: 0,
                width: 5,
                height: 4
            }
        );

        // Spec scenario: completely outside canvas returns None
        assert_eq!(
            SelectionRect::from_points_clamped(Point::new(-20, -20), Point::new(-1, -1), 100, 80),
            None
        );
        assert_eq!(
            SelectionRect::from_points_clamped(Point::new(100, 80), Point::new(120, 90), 100, 80),
            None
        );
    }

    #[test]
    fn selection_buffer_validation_and_pixel_access() {
        assert_eq!(
            SelectionBuffer::from_rgba(0, 2, vec![]),
            Err(CanvasError::ZeroDimension {
                width: 0,
                height: 2
            })
        );
        assert_eq!(
            SelectionBuffer::from_rgba(2, 2, vec![0; 8]),
            Err(CanvasError::BufferLengthMismatch {
                expected: 16,
                actual: 8
            })
        );
        let buf = SelectionBuffer::from_rgba(
            2,
            1,
            [Color::RED.to_rgba_bytes(), Color::BLUE.to_rgba_bytes()].concat(),
        )
        .unwrap();
        assert_eq!(buf.width(), 2);
        assert_eq!(buf.height(), 1);
        assert_eq!(buf.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(buf.get_pixel(1, 0), Some(Color::BLUE));
        assert_eq!(buf.get_pixel(2, 0), None);
        assert_eq!(buf.get_pixel(0, 1), None);
    }

    #[test]
    fn copy_clear_and_out_of_bounds_guards() {
        let mut canvas = Canvas::new(5, 5, Color::WHITE).unwrap();
        assert!(canvas.set_pixel(1, 1, Color::RED));
        assert!(canvas.set_pixel(2, 1, Color::GREEN));
        assert!(canvas.set_pixel(1, 2, Color::BLUE));
        assert!(canvas.set_pixel(2, 2, Color::BLACK));
        canvas.mark_clean();

        // Out-of-bounds copy returns None; out-of-bounds clear returns false & keeps clean
        let oob = SelectionRect::new(4, 4, 3, 3).unwrap();
        assert_eq!(canvas.copy_region(oob), None);
        let far = SelectionRect::new(10, 10, 2, 2).unwrap();
        assert!(!canvas.clear_region(far, Color::YELLOW));
        assert!(!canvas.is_dirty());

        let rect = SelectionRect::new(1, 1, 2, 2).unwrap();
        let patch = canvas.copy_region(rect).unwrap();
        assert_eq!(patch.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(patch.get_pixel(1, 0), Some(Color::GREEN));
        assert_eq!(patch.get_pixel(0, 1), Some(Color::BLUE));
        assert_eq!(patch.get_pixel(1, 1), Some(Color::BLACK));

        assert!(canvas.clear_region(rect, Color::YELLOW));
        assert!(canvas.is_dirty());
        assert_eq!(canvas.get_pixel(1, 1), Some(Color::YELLOW));
        assert_eq!(canvas.get_pixel(2, 2), Some(Color::YELLOW));
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::WHITE));
    }

    #[test]
    fn blit_region_clipping_and_preview_non_mutating() {
        let mut canvas = Canvas::new(4, 4, Color::WHITE).unwrap();
        let patch = SelectionBuffer::from_rgba(
            2,
            2,
            [
                Color::RED.to_rgba_bytes(),
                Color::GREEN.to_rgba_bytes(),
                Color::BLUE.to_rgba_bytes(),
                Color::BLACK.to_rgba_bytes(),
            ]
            .concat(),
        )
        .unwrap();

        // Non-mutating preview partially off top-left
        let mut preview = Vec::new();
        canvas.copy_rgba_with_selection_preview(&mut preview, Point::new(-1, -1), &patch);
        assert!(!canvas.is_dirty());
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::WHITE));
        let preview_canvas = Canvas::from_rgba(4, 4, preview).unwrap();
        assert_eq!(preview_canvas.get_pixel(0, 0), Some(Color::BLACK));
        assert_eq!(preview_canvas.get_pixel(1, 0), Some(Color::WHITE));

        // Completely off-canvas blit is a clean no-op
        assert!(!canvas.blit_region(Point::new(-5, -5), &patch));
        assert!(!canvas.blit_region(Point::new(10, 10), &patch));
        assert!(!canvas.is_dirty());

        // Partially off bottom-right blit clips cleanly and marks dirty
        assert!(canvas.blit_region(Point::new(3, 3), &patch));
        assert!(canvas.is_dirty());
        assert_eq!(canvas.get_pixel(3, 3), Some(Color::RED));
        assert_eq!(canvas.get_pixel(2, 3), Some(Color::WHITE));
    }

    #[test]
    fn crop_preserves_pixels_and_rejects_outside_bounds() {
        let mut canvas = Canvas::new(4, 4, Color::WHITE).unwrap();
        assert!(canvas.set_pixel(1, 2, Color::RED));
        assert!(canvas.set_pixel(2, 2, Color::GREEN));
        assert!(canvas.set_pixel(1, 3, Color::BLUE));
        canvas.mark_clean();

        let outside = SelectionRect::new(10, 10, 2, 2).unwrap();
        assert_eq!(
            canvas.crop(outside),
            Err(CanvasError::ZeroDimension {
                width: 0,
                height: 0
            })
        );
        assert!(!canvas.is_dirty());

        let rect = SelectionRect::new(1, 2, 2, 2).unwrap();
        canvas.crop(rect).unwrap();
        assert!(canvas.is_dirty());
        assert_eq!(canvas.width(), 2);
        assert_eq!(canvas.height(), 2);
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(canvas.get_pixel(1, 0), Some(Color::GREEN));
        assert_eq!(canvas.get_pixel(0, 1), Some(Color::BLUE));
        assert_eq!(canvas.get_pixel(1, 1), Some(Color::WHITE));
    }

    #[test]
    fn composite_region_blends_alpha_and_clips_bounds() {
        let mut canvas = Canvas::new(4, 4, Color::WHITE).unwrap();
        // Set (1, 1) to transparent to test blending onto non-opaque destination
        assert!(canvas.set_pixel(1, 1, Color::TRANSPARENT));
        // Set (2, 1) to semi-transparent blue
        assert!(canvas.set_pixel(2, 1, Color::rgba(0, 0, 255, 128)));
        canvas.mark_clean();

        // All-transparent patch does not dirty the canvas
        let clear_patch =
            SelectionBuffer::from_rgba(2, 2, [Color::TRANSPARENT.to_rgba_bytes(); 4].concat())
                .unwrap();
        assert!(!canvas.composite_region(Point::new(0, 0), &clear_patch));
        assert!(!canvas.is_dirty());

        // Completely out-of-bounds patch does not dirty the canvas
        let opaque_patch =
            SelectionBuffer::from_rgba(1, 1, Color::RED.to_rgba_bytes().to_vec()).unwrap();
        assert!(!canvas.composite_region(Point::new(-2, 0), &opaque_patch));
        assert!(!canvas.composite_region(Point::new(4, 4), &opaque_patch));
        assert!(!canvas.is_dirty());

        // Mixed patch:
        // (0,0): transparent -> keeps WHITE at (0,0)
        // (1,0): opaque RED -> overwrites WHITE at (1,0)
        // (0,1): semi-transparent RED (255,0,0,128) over WHITE (255,255,255,255)
        // (1,1): semi-transparent RED (255,0,0,128) over TRANSPARENT (0,0,0,0)
        let mixed = SelectionBuffer::from_rgba(
            2,
            2,
            [
                Color::TRANSPARENT.to_rgba_bytes(),
                Color::RED.to_rgba_bytes(),
                Color::rgba(255, 0, 0, 128).to_rgba_bytes(),
                Color::rgba(255, 0, 0, 128).to_rgba_bytes(),
            ]
            .concat(),
        )
        .unwrap();

        assert!(canvas.composite_region(Point::new(0, 0), &mixed));
        assert!(canvas.is_dirty());
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::WHITE));
        assert_eq!(canvas.get_pixel(1, 0), Some(Color::RED));
        // Semi-transparent red over opaque white: r=255, g/b ~= 127, a=255
        let blended_white = canvas.get_pixel(0, 1).unwrap();
        assert_eq!(blended_white.a, 255);
        assert_eq!(blended_white.r, 255);
        assert!((126..=128).contains(&blended_white.g));
        assert!((126..=128).contains(&blended_white.b));
        // Semi-transparent red over transparent: exact source pixel
        assert_eq!(canvas.get_pixel(1, 1), Some(Color::rgba(255, 0, 0, 128)));

        // Blend semi-transparent red over semi-transparent blue at (2, 1)
        let semi_red =
            SelectionBuffer::from_rgba(1, 1, Color::rgba(255, 0, 0, 128).to_rgba_bytes().to_vec())
                .unwrap();
        assert!(canvas.composite_region(Point::new(2, 1), &semi_red));
        let blended_semi = canvas.get_pixel(2, 1).unwrap();
        assert!(blended_semi.a > 128 && blended_semi.a < 255);
        assert!(blended_semi.r > 150);
        assert!(blended_semi.b > 50 && blended_semi.b < 150);
    }

    #[test]
    fn copy_rgba_with_composite_preview_is_non_mutating_and_clips() {
        let canvas = Canvas::new(4, 4, Color::WHITE).unwrap();
        assert!(!canvas.is_dirty());

        let patch = SelectionBuffer::from_rgba(
            2,
            2,
            [
                Color::RED.to_rgba_bytes(),
                Color::TRANSPARENT.to_rgba_bytes(),
                Color::TRANSPARENT.to_rgba_bytes(),
                Color::BLUE.to_rgba_bytes(),
            ]
            .concat(),
        )
        .unwrap();

        let mut preview = Vec::new();
        canvas.copy_rgba_with_composite_preview(&mut preview, Point::new(-1, -1), &patch);
        assert!(!canvas.is_dirty());
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::WHITE));

        let preview_canvas = Canvas::from_rgba(4, 4, preview).unwrap();
        assert_eq!(preview_canvas.get_pixel(0, 0), Some(Color::BLUE));
        assert_eq!(preview_canvas.get_pixel(1, 0), Some(Color::WHITE));
    }

    #[test]
    fn composite_region_preserves_exact_same_color_low_alpha() {
        let mut canvas = Canvas::new(1, 1, Color::rgba(255, 255, 255, 8)).unwrap();
        let patch = SelectionBuffer::from_rgba(
            1,
            1,
            Color::rgba(255, 255, 255, 8).to_rgba_bytes().to_vec(),
        )
        .unwrap();
        assert!(canvas.composite_region(Point::new(0, 0), &patch));
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::rgba(255, 255, 255, 16)));
    }

    #[test]
    fn compute_placement_geometry_projects_and_rejects_off_canvas() {
        let geom = super::compute_placement_geometry(4, 4, 8, 6, Point::new(0, 0)).unwrap();
        assert_eq!((geom.projected_width, geom.projected_height), (8, 6));
        assert!(geom.needs_expand);
        assert_eq!(geom.bounds, SelectionRect::new(0, 0, 8, 6).unwrap());

        let no_expand = super::compute_placement_geometry(8, 8, 4, 4, Point::new(2, 2)).unwrap();
        assert!(!no_expand.needs_expand);
        assert_eq!(no_expand.bounds, SelectionRect::new(2, 2, 4, 4).unwrap());

        assert!(super::compute_placement_geometry(4, 4, 8, 8, Point::new(20, 20)).is_err());
    }

    #[test]
    fn compute_placement_geometry_clips_a_patch_partly_outside_negative_origin() {
        let geom = super::compute_placement_geometry(4, 4, 4, 4, Point::new(-2, 1)).unwrap();

        assert_eq!((geom.projected_width, geom.projected_height), (4, 4));
        assert!(!geom.needs_expand);
        assert_eq!(geom.bounds, SelectionRect::new(0, 1, 2, 3).unwrap());
    }

    #[test]
    fn selection_buffer_resize_stretch_and_has_transparency() {
        let pixels = [
            Color::RED.to_rgba_bytes(),
            Color::rgba(0, 255, 0, 128).to_rgba_bytes(),
            Color::BLUE.to_rgba_bytes(),
            Color::TRANSPARENT.to_rgba_bytes(),
        ]
        .concat();
        let buf = SelectionBuffer::from_rgba(2, 2, pixels).unwrap();
        assert!(buf.has_transparency());

        let opaque = SelectionBuffer::from_rgba(1, 1, Color::RED.to_rgba_bytes().to_vec()).unwrap();
        assert!(!opaque.has_transparency());

        // Same dimensions -> clone
        assert_eq!(buf.resize_stretch(2, 2).unwrap(), buf);

        // Upscale 2x2 -> 4x4 nearest neighbor
        let up = buf.resize_stretch(4, 4).unwrap();
        assert_eq!((up.width(), up.height()), (4, 4));
        assert_eq!(up.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(up.get_pixel(1, 1), Some(Color::RED));
        assert_eq!(up.get_pixel(2, 0), Some(Color::rgba(0, 255, 0, 128)));
        assert_eq!(up.get_pixel(3, 3), Some(Color::TRANSPARENT));

        // Downscale 4x4 -> 2x2 and 1x1
        let down = up.resize_stretch(2, 2).unwrap();
        assert_eq!(down, buf);
        let one = buf.resize_stretch(1, 1).unwrap();
        assert_eq!(one.get_pixel(0, 0), Some(Color::RED));

        // Zero and over-budget rejections
        assert_eq!(
            buf.resize_stretch(0, 2),
            Err(CanvasError::ZeroDimension {
                width: 0,
                height: 2
            })
        );
        assert!(buf.resize_stretch(16_385, 1).is_err());
        assert!(buf.resize_stretch(4097, 4096).is_err());
    }
}
