//! Pixel canvas buffer, coordinate type, and canvas validation errors.

use std::fmt;

use crate::color::Color;
use crate::io::{MAX_CANVAS_RGBA_BYTES, MAX_PNG_DIMENSION};

/// Signed 2D integer pixel coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Point {
    /// Horizontal coordinate (`0` is the left edge).
    pub x: i32,
    /// Vertical coordinate (`0` is the top edge).
    pub y: i32,
}

impl Point {
    /// Creates a new [`Point`] at `(x, y)`.
    #[must_use]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Errors returned when constructing or resizing a [`Canvas`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanvasError {
    /// Width or height is zero.
    ZeroDimension {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
    },
    /// Pixel count or RGBA byte length overflows `u32` or `usize`.
    DimensionsOverflow {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
    },
    /// Provided RGBA buffer length does not match `width * height * 4`.
    BufferLengthMismatch {
        /// Expected byte length (`width * height * 4`).
        expected: usize,
        /// Actual byte length supplied.
        actual: usize,
    },
}

impl fmt::Display for CanvasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroDimension { width, height } => {
                write!(
                    f,
                    "canvas dimensions must be non-zero, got {width}x{height}"
                )
            }
            Self::DimensionsOverflow { width, height } => {
                write!(
                    f,
                    "canvas dimensions overflow buffer size: {width}x{height}"
                )
            }
            Self::BufferLengthMismatch { expected, actual } => {
                write!(
                    f,
                    "RGBA buffer length mismatch: expected {expected} bytes, got {actual}"
                )
            }
        }
    }
}

impl std::error::Error for CanvasError {}

/// Algorithm used when resizing a [`Canvas`] to different dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ResizeMode {
    /// Preserve overlapping top-left pixels and fill exposed area with `fill`.
    #[default]
    Crop,
    /// Resample the full image to target dimensions with nearest-neighbor sampling.
    Stretch,
}

impl ResizeMode {
    /// All supported resize modes in canonical wire order.
    pub const ALL: [Self; 2] = [Self::Crop, Self::Stretch];

    /// Returns the lowercase wire name (`"crop"` or `"stretch"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Crop => "crop",
            Self::Stretch => "stretch",
        }
    }

    /// Parses a lowercase wire resize mode (`"crop"` or `"stretch"`).
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.as_str() == raw)
    }
}

/// Tightly-packed RGBA8 pixel buffer with dirty tracking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    dirty: bool,
}

impl Canvas {
    /// Validates that `width x height` is non-zero, at most [`MAX_PNG_DIMENSION`]
    /// per side, does not overflow, and fits within [`MAX_CANVAS_RGBA_BYTES`],
    /// returning the exact RGBA byte length.
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`] if `width == 0` or `height == 0`,
    /// or [`CanvasError::DimensionsOverflow`] if either side exceeds
    /// [`MAX_PNG_DIMENSION`] or `width * height * 4` overflows or exceeds
    /// [`MAX_CANVAS_RGBA_BYTES`].
    pub fn validate_dimensions(width: u32, height: u32) -> Result<usize, CanvasError> {
        Self::checked_byte_len(width, height)
    }

    /// Computes the exact RGBA byte count for `width x height`, rejecting zero,
    /// oversized (`> MAX_PNG_DIMENSION` per side), overflowing, or over-budget
    /// (`> MAX_CANVAS_RGBA_BYTES`) sizes.
    pub(crate) fn checked_byte_len(width: u32, height: u32) -> Result<usize, CanvasError> {
        if width == 0 || height == 0 {
            return Err(CanvasError::ZeroDimension { width, height });
        }
        if width > MAX_PNG_DIMENSION || height > MAX_PNG_DIMENSION {
            return Err(CanvasError::DimensionsOverflow { width, height });
        }
        let bytes = width
            .checked_mul(height)
            .and_then(|px| px.checked_mul(4))
            .and_then(|bytes| usize::try_from(bytes).ok())
            .ok_or(CanvasError::DimensionsOverflow { width, height })?;
        if bytes > MAX_CANVAS_RGBA_BYTES {
            return Err(CanvasError::DimensionsOverflow { width, height });
        }
        Ok(bytes)
    }

    pub(crate) fn validate_rgba(width: u32, height: u32, actual: usize) -> Result<(), CanvasError> {
        let expected = Self::checked_byte_len(width, height)?;
        if actual != expected {
            return Err(CanvasError::BufferLengthMismatch { expected, actual });
        }
        Ok(())
    }

    /// Allocates an RGBA buffer of `byte_len` bytes filled with `fill`.
    fn filled_buffer(byte_len: usize, fill: Color) -> Vec<u8> {
        let mut pixels = vec![0_u8; byte_len];
        let rgba = fill.to_rgba_bytes();
        for chunk in pixels.as_chunks_mut::<4>().0 {
            *chunk = rgba;
        }
        pixels
    }

    /// Creates a new canvas filled with `fill` (`is_dirty() == false`).
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`] if `width == 0` or `height == 0`,
    /// or [`CanvasError::DimensionsOverflow`] if either side exceeds
    /// [`MAX_PNG_DIMENSION`] or `width * height * 4` overflows or exceeds
    /// [`MAX_CANVAS_RGBA_BYTES`].
    pub fn new(width: u32, height: u32, fill: Color) -> Result<Self, CanvasError> {
        let byte_len = Self::checked_byte_len(width, height)?;
        let pixels = Self::filled_buffer(byte_len, fill);
        Ok(Self {
            width,
            height,
            pixels,
            dirty: false,
        })
    }

    /// Constructs a canvas from an existing tightly-packed RGBA8 buffer (`is_dirty() == false`).
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`], [`CanvasError::DimensionsOverflow`], or
    /// [`CanvasError::BufferLengthMismatch`] if `pixels.len() != width * height * 4`.
    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, CanvasError> {
        Self::validate_rgba(width, height, pixels.len())?;
        Ok(Self {
            width,
            height,
            pixels,
            dirty: false,
        })
    }

    /// Returns a nearest-neighbor downscaled copy whose longer side is at most
    /// `max_side` pixels (at least `1`), keeping the aspect ratio. A canvas that
    /// already fits is copied unscaled; thumbnails are never upscaled.
    #[must_use]
    pub fn thumbnail(&self, max_side: u32) -> Self {
        let longer = u64::from(self.width.max(self.height));
        let limit = u64::from(max_side.max(1));
        if longer <= limit {
            let mut copy = self.clone();
            copy.dirty = false;
            return copy;
        }
        let scale =
            |side: u32| u32::try_from((u64::from(side) * limit / longer).max(1)).unwrap_or(1);
        let (width, height) = (scale(self.width), scale(self.height));
        let mut pixels = Vec::with_capacity((width as usize) * (height as usize) * 4);
        for row in 0..height {
            let src_y = u64::from(row) * u64::from(self.height) / u64::from(height);
            for col in 0..width {
                let src_x = u64::from(col) * u64::from(self.width) / u64::from(width);
                let offset = usize::try_from((src_y * u64::from(self.width) + src_x) * 4)
                    .unwrap_or(usize::MAX);
                let rgba = self
                    .pixels
                    .get(offset..offset.saturating_add(4))
                    .unwrap_or(&[0, 0, 0, 0]);
                pixels.extend_from_slice(rgba);
            }
        }
        Self {
            width,
            height,
            pixels,
            dirty: false,
        }
    }

    /// Returns the bounding rectangle `(x, y, width, height)` of the pixels that
    /// differ from `other`: `None` when both canvases are identical, and the full
    /// rectangle of `self` when their dimensions differ.
    #[must_use]
    pub fn diff_bounds(&self, other: &Self) -> Option<(u32, u32, u32, u32)> {
        if self.width != other.width || self.height != other.height {
            return Some((0, 0, self.width, self.height));
        }
        let stride = (self.width as usize) * 4;
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        let rows = self
            .pixels
            .chunks_exact(stride)
            .zip(other.pixels.chunks_exact(stride));
        for (row, (mine, theirs)) in (0_u32..).zip(rows) {
            if mine == theirs {
                continue;
            }
            let differs = |(a, b): (&[u8; 4], &[u8; 4])| a != b;
            let pairs = || {
                let (mine, theirs) = (mine.as_chunks::<4>().0, theirs.as_chunks::<4>().0);
                mine.iter().zip(theirs.iter())
            };
            let Some(first) = pairs().position(differs) else {
                continue;
            };
            let last = pairs().rposition(differs).unwrap_or(first);
            let first = u32::try_from(first).unwrap_or(0);
            let last = u32::try_from(last).unwrap_or(first);
            bounds = Some(
                bounds.map_or((first, row, last, row), |(min_x, min_y, max_x, _)| {
                    (min_x.min(first), min_y, max_x.max(last), row)
                }),
            );
        }
        bounds.map(|(min_x, min_y, max_x, max_y)| {
            (min_x, min_y, max_x - min_x + 1, max_y - min_y + 1)
        })
    }

    /// Returns the canvas width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Returns the canvas height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Returns `true` if the canvas has unsaved edits.
    #[must_use]
    pub const fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Clears the dirty flag (for example, after saving to disk).
    pub const fn mark_clean(&mut self) {
        self.dirty = false;
    }

    /// Sets the dirty flag.
    pub const fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Returns the tightly-packed RGBA8 pixel buffer in row-major top-to-bottom order.
    #[must_use]
    pub fn as_rgba(&self) -> &[u8] {
        &self.pixels
    }

    /// Consumes the canvas and returns the underlying RGBA8 byte buffer.
    #[must_use]
    pub(crate) fn into_rgba(self) -> Vec<u8> {
        self.pixels
    }

    /// Returns mutable access to the underlying RGBA8 pixel buffer.
    #[must_use]
    pub(crate) fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }

    /// Replaces the canvas dimensions and pixel buffer, marking the canvas dirty.
    pub(crate) fn replace_rgba(&mut self, width: u32, height: u32, pixels: Vec<u8>) {
        self.width = width;
        self.height = height;
        self.pixels = pixels;
        self.dirty = true;
    }

    /// Returns `true` when `(x, y)` lies inside `[0, width) x [0, height)`.
    #[must_use]
    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        u32::try_from(x).is_ok_and(|ux| ux < self.width)
            && u32::try_from(y).is_ok_and(|uy| uy < self.height)
    }

    /// Computes the starting byte offset of `(x, y)` in `self.pixels` if in bounds.
    fn pixel_offset(&self, x: i32, y: i32) -> Option<usize> {
        let ux = u32::try_from(x).ok()?;
        let uy = u32::try_from(y).ok()?;
        if ux >= self.width || uy >= self.height {
            return None;
        }
        let width_usize = usize::try_from(self.width).ok()?;
        let row = usize::try_from(uy).ok()?.checked_mul(width_usize)?;
        let pixel_idx = row.checked_add(usize::try_from(ux).ok()?)?;
        pixel_idx.checked_mul(4)
    }

    /// Reads the pixel color at `(x, y)`, returning `None` if out of bounds.
    #[must_use]
    pub fn get_pixel(&self, x: i32, y: i32) -> Option<Color> {
        let start = self.pixel_offset(x, y)?;
        let end = start.checked_add(4)?;
        let slice = self.pixels.get(start..end)?;
        let bytes: [u8; 4] = slice.try_into().ok()?;
        Some(Color::from_rgba_bytes(bytes))
    }

    /// Sets the pixel at `(x, y)` if in bounds; returns `true` if modified.
    /// Out-of-bounds coordinates are a no-op (`false`) and leave `dirty` unchanged.
    pub fn set_pixel(&mut self, x: i32, y: i32, color: Color) -> bool {
        let Some(start) = self.pixel_offset(x, y) else {
            return false;
        };
        let Some(end) = start.checked_add(4) else {
            return false;
        };
        let Some(slice) = self.pixels.get_mut(start..end) else {
            return false;
        };
        slice.copy_from_slice(&color.to_rgba_bytes());
        self.dirty = true;
        true
    }

    /// Fills every pixel with `color` and marks the canvas dirty.
    pub fn clear(&mut self, color: Color) {
        let rgba = color.to_rgba_bytes();
        for chunk in self.pixels.as_chunks_mut::<4>().0 {
            *chunk = rgba;
        }
        self.dirty = true;
    }

    /// Computes the RGBA row stride in bytes for `width`, returning an overflow error with `(width, height)`.
    fn checked_stride(width: u32, height: u32) -> Result<usize, CanvasError> {
        usize::try_from(width)
            .ok()
            .and_then(|w| w.checked_mul(4))
            .ok_or(CanvasError::DimensionsOverflow { width, height })
    }

    /// Resizes the canvas, preserving overlapping top-left pixels and filling
    /// newly exposed regions with `fill`. No-op (leaves `dirty` unchanged) if
    /// dimensions are identical.
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`] or [`CanvasError::DimensionsOverflow`]
    /// if the new dimensions are zero, exceed [`MAX_PNG_DIMENSION`] per side,
    /// overflow, or exceed [`MAX_CANVAS_RGBA_BYTES`].
    pub fn resize(
        &mut self,
        new_width: u32,
        new_height: u32,
        fill: Color,
    ) -> Result<(), CanvasError> {
        if new_width == self.width && new_height == self.height {
            return Ok(());
        }

        let new_byte_len = Self::checked_byte_len(new_width, new_height)?;
        let mut new_pixels = Self::filled_buffer(new_byte_len, fill);

        let copy_w = usize::try_from(self.width.min(new_width)).map_err(|_| {
            CanvasError::DimensionsOverflow {
                width: new_width,
                height: new_height,
            }
        })?;
        let copy_h = usize::try_from(self.height.min(new_height)).map_err(|_| {
            CanvasError::DimensionsOverflow {
                width: new_width,
                height: new_height,
            }
        })?;
        let copy_row_bytes = copy_w
            .checked_mul(4)
            .ok_or(CanvasError::DimensionsOverflow {
                width: new_width,
                height: new_height,
            })?;
        let old_stride = Self::checked_stride(self.width, self.height)?;
        let new_stride = Self::checked_stride(new_width, new_height)?;

        for row in 0..copy_h {
            let src_start = row * old_stride;
            let src_end = src_start + copy_row_bytes;
            let dst_start = row * new_stride;
            let dst_end = dst_start + copy_row_bytes;

            if let (Some(src), Some(dst)) = (
                self.pixels.get(src_start..src_end),
                new_pixels.get_mut(dst_start..dst_end),
            ) {
                dst.copy_from_slice(src);
            }
        }

        self.width = new_width;
        self.height = new_height;
        self.pixels = new_pixels;
        self.dirty = true;
        Ok(())
    }

    /// Resizes the canvas using nearest-neighbor sampling with exact integer
    /// floor mapping (`src = dst * old / new`). No-op (leaves `dirty` unchanged)
    /// if dimensions are identical.
    ///
    /// # Errors
    /// Returns [`CanvasError::ZeroDimension`] or [`CanvasError::DimensionsOverflow`]
    /// if the new dimensions are zero, exceed [`MAX_PNG_DIMENSION`] per side,
    /// overflow, or exceed [`MAX_CANVAS_RGBA_BYTES`].
    pub fn resize_stretch(&mut self, new_width: u32, new_height: u32) -> Result<(), CanvasError> {
        if new_width == self.width && new_height == self.height {
            return Ok(());
        }

        let new_pixels = Self::stretch_rgba_pixels(
            &self.pixels,
            self.width,
            self.height,
            new_width,
            new_height,
        )?;
        self.width = new_width;
        self.height = new_height;
        self.pixels = new_pixels;
        self.dirty = true;
        Ok(())
    }

    pub(crate) fn stretch_rgba_pixels(
        src_pixels: &[u8],
        old_width: u32,
        old_height: u32,
        new_width: u32,
        new_height: u32,
    ) -> Result<Vec<u8>, CanvasError> {
        let new_byte_len = Self::checked_byte_len(new_width, new_height)?;
        let src_cols = u64::from(old_width);
        let src_rows = u64::from(old_height);
        let dst_cols = u64::from(new_width);
        let dst_rows = u64::from(new_height);

        let overflow = || CanvasError::DimensionsOverflow {
            width: new_width,
            height: new_height,
        };
        let old_stride = Self::checked_stride(old_width, old_height)?;
        let new_stride = Self::checked_stride(new_width, new_height)?;

        let mut new_pixels = vec![0_u8; new_byte_len];
        for row in 0..new_height {
            let src_y =
                usize::try_from((u64::from(row) * src_rows) / dst_rows).map_err(|_| overflow())?;
            let dst_y = usize::try_from(row).map_err(|_| overflow())?;
            let src_row_start = src_y.checked_mul(old_stride).ok_or_else(overflow)?;
            let dst_row_start = dst_y.checked_mul(new_stride).ok_or_else(overflow)?;
            for col in 0..new_width {
                let src_x = usize::try_from((u64::from(col) * src_cols) / dst_cols)
                    .map_err(|_| overflow())?;
                let dst_x = usize::try_from(col).map_err(|_| overflow())?;
                let src_offset = src_x
                    .checked_mul(4)
                    .and_then(|bx| src_row_start.checked_add(bx))
                    .ok_or_else(overflow)?;
                let dst_offset = dst_x
                    .checked_mul(4)
                    .and_then(|bx| dst_row_start.checked_add(bx))
                    .ok_or_else(overflow)?;
                if let (Some(src), Some(dst)) = (
                    src_pixels.get(src_offset..src_offset.saturating_add(4)),
                    new_pixels.get_mut(dst_offset..dst_offset.saturating_add(4)),
                ) {
                    dst.copy_from_slice(src);
                }
            }
        }
        Ok(new_pixels)
    }

    /// Fills the axis-aligned rectangle `[x0, x1) x [y0, y1)` clipped to the canvas bounds.
    /// Marks `dirty` and returns `true` when at least one pixel lies within bounds.
    pub(crate) fn fill_clipped_rect(
        &mut self,
        x0: i64,
        y0: i64,
        x1: i64,
        y1: i64,
        fill: Color,
    ) -> bool {
        let cx0 = x0.max(0);
        let cy0 = y0.max(0);
        let cx1 = x1.min(i64::from(self.width));
        let cy1 = y1.min(i64::from(self.height));
        if cx0 >= cx1 || cy0 >= cy1 {
            return false;
        }

        let Some(stride) = usize::try_from(self.width)
            .ok()
            .and_then(|w| w.checked_mul(4))
        else {
            return false;
        };
        let Some(row_bytes) = usize::try_from(cx1 - cx0)
            .ok()
            .and_then(|w| w.checked_mul(4))
        else {
            return false;
        };
        let Some(x_bytes) = usize::try_from(cx0).ok().and_then(|x| x.checked_mul(4)) else {
            return false;
        };
        let Ok(start_row) = usize::try_from(cy0) else {
            return false;
        };
        let Ok(rows) = usize::try_from(cy1 - cy0) else {
            return false;
        };

        let rgba = fill.to_rgba_bytes();
        for row in 0..rows {
            let Some(row_start) = start_row
                .checked_add(row)
                .and_then(|r| r.checked_mul(stride))
                .and_then(|s| s.checked_add(x_bytes))
            else {
                return false;
            };
            let Some(row_end) = row_start.checked_add(row_bytes) else {
                return false;
            };
            if let Some(dst_row) = self.pixels.get_mut(row_start..row_end) {
                for chunk in dst_row.as_chunks_mut::<4>().0 {
                    *chunk = rgba;
                }
            }
        }

        self.dirty = true;
        true
    }

    /// Copies `self.as_rgba()` into `out`, runs `draw` against a temporary [`Canvas`] backed
    /// by `out`, and moves the buffer back into `out` without mutating `self`.
    pub(crate) fn copy_rgba_with_scratch(&self, out: &mut Vec<u8>, draw: impl FnOnce(&mut Self)) {
        out.clear();
        out.extend_from_slice(self.as_rgba());
        let buf = std::mem::take(out);
        if let Ok(mut preview) = Self::from_rgba(self.width, self.height(), buf) {
            draw(&mut preview);
            *out = preview.into_rgba();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Canvas, CanvasError, Point, ResizeMode};
    use crate::color::Color;

    #[test]
    fn point_new_and_default() {
        assert_eq!(Point::new(3, -5), Point { x: 3, y: -5 });
        assert_eq!(Point::default(), Point { x: 0, y: 0 });
    }

    #[test]
    fn canvas_new_rejects_zero_and_overflow() {
        assert_eq!(
            Canvas::new(0, 10, Color::WHITE),
            Err(CanvasError::ZeroDimension {
                width: 0,
                height: 10
            })
        );
        assert_eq!(
            Canvas::new(10, 0, Color::WHITE),
            Err(CanvasError::ZeroDimension {
                width: 10,
                height: 0
            })
        );
        assert_eq!(
            Canvas::new(0, 0, Color::WHITE),
            Err(CanvasError::ZeroDimension {
                width: 0,
                height: 0
            })
        );
        assert_eq!(
            Canvas::new(u32::MAX, 2, Color::WHITE),
            Err(CanvasError::DimensionsOverflow {
                width: u32::MAX,
                height: 2
            })
        );
    }

    #[test]
    fn canvas_error_display_messages() {
        let zero = CanvasError::ZeroDimension {
            width: 0,
            height: 4,
        };
        assert!(zero.to_string().contains("0x4"));

        let overflow = CanvasError::DimensionsOverflow {
            width: u32::MAX,
            height: 2,
        };
        assert!(overflow.to_string().contains("overflow"));

        let mismatch = CanvasError::BufferLengthMismatch {
            expected: 16,
            actual: 12,
        };
        assert!(mismatch.to_string().contains("16"));
        assert!(mismatch.to_string().contains("12"));
    }

    #[test]
    fn from_rgba_validates_length_and_sets_clean() {
        assert_eq!(
            Canvas::from_rgba(2, 2, vec![0; 12]),
            Err(CanvasError::BufferLengthMismatch {
                expected: 16,
                actual: 12
            })
        );

        let bytes = [
            Color::RED.to_rgba_bytes(),
            Color::GREEN.to_rgba_bytes(),
            Color::BLUE.to_rgba_bytes(),
            Color::WHITE.to_rgba_bytes(),
        ]
        .concat();
        let canvas = Canvas::from_rgba(2, 2, bytes.clone()).unwrap();
        assert!(!canvas.is_dirty());
        assert_eq!(canvas.width(), 2);
        assert_eq!(canvas.height(), 2);
        assert_eq!(canvas.as_rgba(), bytes.as_slice());
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(canvas.get_pixel(1, 0), Some(Color::GREEN));
        assert_eq!(canvas.get_pixel(0, 1), Some(Color::BLUE));
        assert_eq!(canvas.get_pixel(1, 1), Some(Color::WHITE));
    }

    #[test]
    fn one_by_one_bounds_set_get_and_dirty_flags() {
        let mut canvas = Canvas::new(1, 1, Color::WHITE).unwrap();
        assert!(!canvas.is_dirty());
        assert!(canvas.in_bounds(0, 0));
        assert!(!canvas.in_bounds(-1, 0));
        assert!(!canvas.in_bounds(0, -1));
        assert!(!canvas.in_bounds(1, 0));
        assert!(!canvas.in_bounds(0, 1));

        assert!(!canvas.set_pixel(-1, 0, Color::RED));
        assert!(!canvas.set_pixel(1, 0, Color::RED));
        assert!(!canvas.set_pixel(0, 1, Color::RED));
        assert!(!canvas.is_dirty());
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::WHITE));
        assert_eq!(canvas.get_pixel(-1, 0), None);
        assert_eq!(canvas.get_pixel(1, 1), None);

        assert!(canvas.set_pixel(0, 0, Color::RED));
        assert!(canvas.is_dirty());
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::RED));

        canvas.mark_clean();
        assert!(!canvas.is_dirty());

        canvas.mark_dirty();
        assert!(canvas.is_dirty());

        canvas.mark_clean();
        canvas.clear(Color::BLUE);
        assert!(canvas.is_dirty());
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::BLUE));
    }

    #[test]
    fn resize_grow_shrink_noop_and_invalid() {
        let mut canvas = Canvas::new(2, 2, Color::WHITE).unwrap();
        assert!(canvas.set_pixel(0, 0, Color::RED));
        assert!(canvas.set_pixel(1, 1, Color::BLUE));
        canvas.mark_clean();

        // Identical dimensions: no-op, leaves dirty == false
        canvas.resize(2, 2, Color::BLACK).unwrap();
        assert!(!canvas.is_dirty());
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::RED));

        // Invalid dimensions: returns error and leaves canvas intact
        assert_eq!(
            canvas.resize(0, 5, Color::BLACK),
            Err(CanvasError::ZeroDimension {
                width: 0,
                height: 5
            })
        );
        assert_eq!(
            canvas.resize(u32::MAX, 2, Color::BLACK),
            Err(CanvasError::DimensionsOverflow {
                width: u32::MAX,
                height: 2
            })
        );
        assert!(!canvas.is_dirty());
        assert_eq!(canvas.width(), 2);
        assert_eq!(canvas.height(), 2);

        // Grow: preserves top-left, fills new region
        canvas.resize(4, 3, Color::GREEN).unwrap();
        assert!(canvas.is_dirty());
        assert_eq!(canvas.width(), 4);
        assert_eq!(canvas.height(), 3);
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(canvas.get_pixel(1, 1), Some(Color::BLUE));
        assert_eq!(canvas.get_pixel(2, 0), Some(Color::GREEN));
        assert_eq!(canvas.get_pixel(3, 2), Some(Color::GREEN));

        // Shrink: crops bottom-right
        canvas.mark_clean();
        canvas.resize(1, 2, Color::BLACK).unwrap();
        assert!(canvas.is_dirty());
        assert_eq!(canvas.width(), 1);
        assert_eq!(canvas.height(), 2);
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(canvas.get_pixel(0, 1), Some(Color::WHITE));
    }

    fn patterned_2x2() -> Canvas {
        let mut canvas = Canvas::new(2, 2, Color::WHITE).unwrap();
        assert!(canvas.set_pixel(0, 0, Color::RED));
        assert!(canvas.set_pixel(1, 0, Color::GREEN));
        assert!(canvas.set_pixel(0, 1, Color::BLUE));
        assert!(canvas.set_pixel(1, 1, Color::BLACK));
        canvas.mark_clean();
        canvas
    }

    #[test]
    fn resize_stretch_noop_and_invalid_dimensions() {
        assert_eq!(ResizeMode::default(), ResizeMode::Crop);

        let mut canvas = patterned_2x2();

        // Same-size: clean no-op
        canvas.resize_stretch(2, 2).unwrap();
        assert!(!canvas.is_dirty());
        assert_eq!(canvas.get_pixel(1, 1), Some(Color::BLACK));

        // Invalid dimensions: error without mutating canvas or dirty flag
        assert_eq!(
            canvas.resize_stretch(0, 4),
            Err(CanvasError::ZeroDimension {
                width: 0,
                height: 4
            })
        );
        assert_eq!(
            canvas.resize_stretch(u32::MAX, 2),
            Err(CanvasError::DimensionsOverflow {
                width: u32::MAX,
                height: 2
            })
        );
        assert!(!canvas.is_dirty());
        assert_eq!(canvas.width(), 2);
        assert_eq!(canvas.height(), 2);
    }

    #[test]
    fn resize_stretch_upscale_downscale_and_one_by_one() {
        let mut canvas = patterned_2x2();

        // Upscale 2x2 -> 4x4 (exact nearest-neighbor floor mapping)
        canvas.resize_stretch(4, 4).unwrap();
        assert!(canvas.is_dirty());
        assert_eq!((canvas.width(), canvas.height()), (4, 4));
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(canvas.get_pixel(1, 1), Some(Color::RED));
        assert_eq!(canvas.get_pixel(2, 0), Some(Color::GREEN));
        assert_eq!(canvas.get_pixel(3, 1), Some(Color::GREEN));
        assert_eq!(canvas.get_pixel(0, 2), Some(Color::BLUE));
        assert_eq!(canvas.get_pixel(1, 3), Some(Color::BLUE));
        assert_eq!(canvas.get_pixel(2, 2), Some(Color::BLACK));
        assert_eq!(canvas.get_pixel(3, 3), Some(Color::BLACK));

        // Non-integer ratio downscale 4x4 -> 3x3:
        // src = dst * 4 / 3 => indices [0, 1, 2]
        canvas.mark_clean();
        canvas.resize_stretch(3, 3).unwrap();
        assert!(canvas.is_dirty());
        assert_eq!((canvas.width(), canvas.height()), (3, 3));
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(canvas.get_pixel(1, 0), Some(Color::RED));
        assert_eq!(canvas.get_pixel(2, 0), Some(Color::GREEN));
        assert_eq!(canvas.get_pixel(0, 2), Some(Color::BLUE));
        assert_eq!(canvas.get_pixel(2, 2), Some(Color::BLACK));

        // 1x1 downscale picks source (0, 0); 1x1 upscale replicates single pixel
        canvas.mark_clean();
        canvas.resize_stretch(1, 1).unwrap();
        assert!(canvas.is_dirty());
        assert_eq!(canvas.get_pixel(0, 0), Some(Color::RED));
        canvas.resize_stretch(3, 2).unwrap();
        assert_eq!(canvas.get_pixel(2, 1), Some(Color::RED));
    }

    #[test]
    fn thumbnail_downscales_by_nearest_neighbor_and_never_upscales() {
        let mut wide = Canvas::new(8, 4, Color::WHITE).unwrap();
        wide.set_pixel(4, 2, Color::RED);
        let thumb = wide.thumbnail(4);
        assert_eq!((thumb.width(), thumb.height()), (4, 2));
        assert!(!thumb.is_dirty());
        // Destination (2, 1) samples source (4, 2).
        assert_eq!(thumb.get_pixel(2, 1), Some(Color::RED));
        assert_eq!(thumb.get_pixel(0, 0), Some(Color::WHITE));

        // Already small enough: an unscaled clean copy.
        let same = wide.thumbnail(8);
        assert_eq!(same.as_rgba(), wide.as_rgba());
        assert!(!same.is_dirty());
        assert_eq!(wide.thumbnail(100).width(), 8);

        // Extreme aspect ratios keep at least one pixel per side; zero is treated as one.
        let strip = Canvas::new(100, 1, Color::BLACK).unwrap();
        let tiny = strip.thumbnail(10);
        assert_eq!((tiny.width(), tiny.height()), (10, 1));
        let dot = strip.thumbnail(0);
        assert_eq!((dot.width(), dot.height()), (1, 1));
    }

    #[test]
    fn diff_bounds_reports_the_tight_changed_rectangle() {
        let base = Canvas::new(6, 5, Color::WHITE).unwrap();
        assert_eq!(base.diff_bounds(&base.clone()), None);

        let mut edited = base.clone();
        edited.set_pixel(4, 1, Color::RED);
        assert_eq!(edited.diff_bounds(&base), Some((4, 1, 1, 1)));
        edited.set_pixel(1, 3, Color::BLUE);
        assert_eq!(edited.diff_bounds(&base), Some((1, 1, 4, 3)));
        assert_eq!(base.diff_bounds(&edited), Some((1, 1, 4, 3)));

        // Different dimensions: the whole of `self` counts as changed.
        let bigger = Canvas::new(7, 5, Color::WHITE).unwrap();
        assert_eq!(bigger.diff_bounds(&base), Some((0, 0, 7, 5)));
        assert_eq!(base.diff_bounds(&bigger), Some((0, 0, 6, 5)));
    }

    #[test]
    fn per_side_dimension_limit_is_enforced_across_constructors_and_resizes() {
        use crate::io::MAX_PNG_DIMENSION;
        for (width, height) in [
            (MAX_PNG_DIMENSION + 1, 1),
            (1, MAX_PNG_DIMENSION + 1),
            (20_000, 10),
            (10, 20_000),
        ] {
            let expected = CanvasError::DimensionsOverflow { width, height };
            assert_eq!(
                Canvas::validate_dimensions(width, height),
                Err(expected.clone())
            );
            assert_eq!(
                Canvas::new(width, height, Color::WHITE),
                Err(expected.clone())
            );
            assert_eq!(
                Canvas::from_rgba(width, height, Vec::new()),
                Err(expected.clone())
            );

            let mut canvas = patterned_2x2();
            assert_eq!(
                canvas.resize(width, height, Color::WHITE),
                Err(expected.clone())
            );
            assert!(!canvas.is_dirty());
            assert_eq!((canvas.width(), canvas.height()), (2, 2));

            assert_eq!(canvas.resize_stretch(width, height), Err(expected));
            assert!(!canvas.is_dirty());
            assert_eq!((canvas.width(), canvas.height()), (2, 2));
        }

        for (width, height) in [(MAX_PNG_DIMENSION, 1), (1, MAX_PNG_DIMENSION)] {
            let canvas = Canvas::new(width, height, Color::WHITE).unwrap();
            assert_eq!((canvas.width(), canvas.height()), (width, height));
            assert!(!canvas.is_dirty());
        }
    }
}
