//! Pure-Rust RGBA8 image transformations on [`Canvas`] and [`SelectionBuffer`].

use crate::canvas::Canvas;
use crate::selection::SelectionBuffer;

/// Pure pixel or geometric transformation applied to an image buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageTransform {
    /// Rotate 90 degrees clockwise (swaps width and height).
    Rotate90Cw,
    /// Rotate 90 degrees counter-clockwise (swaps width and height).
    Rotate90Ccw,
    /// Rotate 180 degrees.
    Rotate180,
    /// Mirror horizontally (left to right).
    FlipHorizontal,
    /// Mirror vertically (top to bottom).
    FlipVertical,
    /// Invert RGB channels (`255 - c`) while preserving alpha.
    InvertColors,
}

impl ImageTransform {
    /// All supported transformations in canonical wire/schema order.
    pub const ALL: [Self; 6] = [
        Self::FlipHorizontal,
        Self::FlipVertical,
        Self::Rotate90Cw,
        Self::Rotate90Ccw,
        Self::Rotate180,
        Self::InvertColors,
    ];

    /// Returns the canonical `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FlipHorizontal => "flip_horizontal",
            Self::FlipVertical => "flip_vertical",
            Self::Rotate90Cw => "rotate_90_cw",
            Self::Rotate90Ccw => "rotate_90_ccw",
            Self::Rotate180 => "rotate_180",
            Self::InvertColors => "invert_colors",
        }
    }

    /// Parses a canonical `snake_case` wire transform name.
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.as_str() == raw)
    }

    /// Parses a canonical `snake_case` or CLI `kebab-case` transform name.
    #[must_use]
    pub fn from_wire_or_kebab(raw: &str) -> Option<Self> {
        Self::from_wire(raw).or_else(|| {
            Self::ALL.into_iter().find(|op| {
                op.as_str()
                    .bytes()
                    .map(|byte| if byte == b'_' { b'-' } else { byte })
                    .eq(raw.bytes())
            })
        })
    }
}

/// Computes target dimensions `(new_width, new_height)` after applying `transform`.
const fn transformed_dimensions(width: u32, height: u32, transform: ImageTransform) -> (u32, u32) {
    match transform {
        ImageTransform::Rotate90Cw | ImageTransform::Rotate90Ccw => (height, width),
        ImageTransform::Rotate180
        | ImageTransform::FlipHorizontal
        | ImageTransform::FlipVertical
        | ImageTransform::InvertColors => (width, height),
    }
}

/// Maps source `(x, y)` inside `w x h` to destination `(dst_x, dst_y)` for spatial transforms.
const fn map_coord(
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    transform: ImageTransform,
) -> (usize, usize) {
    match transform {
        ImageTransform::Rotate90Cw => (h - 1 - y, x),
        ImageTransform::Rotate90Ccw => (y, w - 1 - x),
        ImageTransform::Rotate180 => (w - 1 - x, h - 1 - y),
        ImageTransform::FlipHorizontal => (w - 1 - x, y),
        ImageTransform::FlipVertical => (x, h - 1 - y),
        ImageTransform::InvertColors => (x, y),
    }
}

/// Bounds-safe RGBA8 buffer transformation helper returning `(new_width, new_height, pixels)`.
fn transform_rgba(
    width: u32,
    height: u32,
    rgba: &[u8],
    transform: ImageTransform,
) -> Option<(u32, u32, Vec<u8>)> {
    let expected_len = Canvas::checked_byte_len(width, height).ok()?;
    if rgba.len() != expected_len {
        return None;
    }

    if matches!(transform, ImageTransform::InvertColors) {
        let mut out = rgba.to_vec();
        for chunk in out.as_chunks_mut::<4>().0 {
            let [r, g, b, a] = *chunk;
            *chunk = [255 - r, 255 - g, 255 - b, a];
        }
        return Some((width, height, out));
    }

    let (new_w, new_h) = transformed_dimensions(width, height, transform);
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;
    let nw = usize::try_from(new_w).ok()?;

    let mut out = vec![0_u8; expected_len];
    for y in 0..h {
        for x in 0..w {
            let (dst_x, dst_y) = map_coord(x, y, w, h, transform);
            let src_idx = y.checked_mul(w)?.checked_add(x)?.checked_mul(4)?;
            let src_end = src_idx.checked_add(4)?;
            let dst_idx = dst_y.checked_mul(nw)?.checked_add(dst_x)?.checked_mul(4)?;
            let dst_end = dst_idx.checked_add(4)?;

            let src_pixel = rgba.get(src_idx..src_end)?;
            let target_pixel = out.get_mut(dst_idx..dst_end)?;
            target_pixel.copy_from_slice(src_pixel);
        }
    }

    Some((new_w, new_h, out))
}

impl Canvas {
    /// Applies `transform` to this canvas in place and marks it dirty.
    pub fn apply_transform(&mut self, transform: ImageTransform) {
        if let Some((new_w, new_h, pixels)) =
            transform_rgba(self.width(), self.height(), self.as_rgba(), transform)
        {
            self.replace_rgba(new_w, new_h, pixels);
        }
    }

    /// Rotates the canvas 90 degrees clockwise, swapping width and height, and marks it dirty.
    pub fn rotate_90_cw(&mut self) {
        self.apply_transform(ImageTransform::Rotate90Cw);
    }

    /// Rotates the canvas 90 degrees counter-clockwise, swapping width and height, and marks it dirty.
    pub fn rotate_90_ccw(&mut self) {
        self.apply_transform(ImageTransform::Rotate90Ccw);
    }

    /// Rotates the canvas 180 degrees and marks it dirty.
    pub fn rotate_180(&mut self) {
        self.apply_transform(ImageTransform::Rotate180);
    }

    /// Flips the canvas horizontally (left to right) and marks it dirty.
    pub fn flip_horizontal(&mut self) {
        self.apply_transform(ImageTransform::FlipHorizontal);
    }

    /// Flips the canvas vertically (top to bottom) and marks it dirty.
    pub fn flip_vertical(&mut self) {
        self.apply_transform(ImageTransform::FlipVertical);
    }

    /// Inverts RGB color channels while preserving alpha, and marks the canvas dirty.
    pub fn invert_colors(&mut self) {
        self.apply_transform(ImageTransform::InvertColors);
    }
}

impl SelectionBuffer {
    /// Applies `transform` to this detached selection pixel patch in place.
    pub fn apply_transform(&mut self, transform: ImageTransform) {
        if let Some((new_w, new_h, pixels)) =
            transform_rgba(self.width(), self.height(), self.as_rgba(), transform)
        {
            self.replace_rgba(new_w, new_h, pixels);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ImageTransform, transform_rgba};
    use crate::canvas::Canvas;
    use crate::color::Color;
    use crate::selection::SelectionBuffer;

    fn distinct_canvas(width: u32, height: u32) -> Canvas {
        let mut pixels = Vec::with_capacity(usize::try_from(width * height * 4).unwrap());
        for y in 0..height {
            for x in 0..width {
                let r = u8::try_from((x * 40 + y * 10) % 256).unwrap();
                let g = u8::try_from((y * 60 + 15) % 256).unwrap();
                let b = u8::try_from((x * 25 + 100) % 256).unwrap();
                let a = u8::try_from(((x + y) * 55 + 20) % 256).unwrap();
                pixels.extend_from_slice(&[r, g, b, a]);
            }
        }
        Canvas::from_rgba(width, height, pixels).unwrap()
    }

    #[test]
    fn rectangular_rotations_swap_dimensions_and_preserve_identities() {
        for (w, h) in [(3, 2), (4, 2)] {
            let orig = distinct_canvas(w, h);
            let mut c = orig.clone();
            assert!(!c.is_dirty());

            // 90° CW swaps dimensions and maps corners accurately
            c.rotate_90_cw();
            assert!(c.is_dirty());
            assert_eq!((c.width(), c.height()), (h, w));
            assert_eq!(
                c.get_pixel(i32::try_from(h - 1).unwrap(), 0),
                orig.get_pixel(0, 0)
            );
            assert_eq!(
                c.get_pixel(0, i32::try_from(w - 1).unwrap()),
                orig.get_pixel(i32::try_from(w - 1).unwrap(), i32::try_from(h - 1).unwrap())
            );

            // CW + CCW restores original pixels and dimensions
            c.rotate_90_ccw();
            assert_eq!((c.width(), c.height()), (w, h));
            assert_eq!(c.as_rgba(), orig.as_rgba());

            // 4x CW restores original
            let mut clockwise_quad = orig.clone();
            for _ in 0..4 {
                clockwise_quad.rotate_90_cw();
            }
            assert_eq!((clockwise_quad.width(), clockwise_quad.height()), (w, h));
            assert_eq!(clockwise_quad.as_rgba(), orig.as_rgba());

            // 4x CCW and CCW + CW restore original
            let mut counter_quad = orig.clone();
            for _ in 0..4 {
                counter_quad.rotate_90_ccw();
            }
            assert_eq!(counter_quad.as_rgba(), orig.as_rgba());

            let mut ccw_cw = orig.clone();
            ccw_cw.rotate_90_ccw();
            assert_eq!((ccw_cw.width(), ccw_cw.height()), (h, w));
            assert_eq!(
                ccw_cw.get_pixel(0, i32::try_from(w - 1).unwrap()),
                orig.get_pixel(0, 0)
            );
            ccw_cw.rotate_90_cw();
            assert_eq!(ccw_cw.as_rgba(), orig.as_rgba());

            // 180° equals two CW rotations and is its own inverse
            let mut r180 = orig.clone();
            r180.rotate_180();
            let mut cw2 = orig.clone();
            cw2.rotate_90_cw();
            cw2.rotate_90_cw();
            assert_eq!((r180.width(), r180.height()), (w, h));
            assert_eq!(r180.as_rgba(), cw2.as_rgba());
            r180.rotate_180();
            assert_eq!(r180.as_rgba(), orig.as_rgba());
        }
    }

    #[test]
    fn flips_and_invert_preserve_alpha_and_identities() {
        let mut orig = Canvas::new(3, 2, Color::WHITE).unwrap();
        assert!(orig.set_pixel(0, 0, Color::rgba(10, 20, 30, 0)));
        assert!(orig.set_pixel(1, 0, Color::rgba(100, 150, 200, 128)));
        assert!(orig.set_pixel(2, 0, Color::rgba(255, 0, 127, 255)));
        assert!(orig.set_pixel(0, 1, Color::rgba(1, 2, 3, 64)));
        assert!(orig.set_pixel(2, 1, Color::rgba(250, 240, 230, 192)));
        orig.mark_clean();

        // Horizontal flip mirrors rows and double flip is identity
        let mut fh = orig.clone();
        fh.flip_horizontal();
        assert!(fh.is_dirty());
        assert_eq!(fh.get_pixel(2, 0), orig.get_pixel(0, 0));
        assert_eq!(fh.get_pixel(0, 0), orig.get_pixel(2, 0));
        assert_eq!(fh.get_pixel(2, 1), orig.get_pixel(0, 1));
        fh.flip_horizontal();
        assert_eq!(fh.as_rgba(), orig.as_rgba());

        // Vertical flip mirrors columns and double flip is identity
        let mut fv = orig.clone();
        fv.flip_vertical();
        assert!(fv.is_dirty());
        assert_eq!(fv.get_pixel(0, 1), orig.get_pixel(0, 0));
        assert_eq!(fv.get_pixel(2, 0), orig.get_pixel(2, 1));
        fv.flip_vertical();
        assert_eq!(fv.as_rgba(), orig.as_rgba());

        // FlipH + FlipV == Rotate180
        let mut fh_fv = orig.clone();
        fh_fv.flip_horizontal();
        fh_fv.flip_vertical();
        let mut r180 = orig.clone();
        r180.rotate_180();
        assert_eq!(fh_fv.as_rgba(), r180.as_rgba());

        // InvertColors inverts RGB while preserving alpha and double invert is identity
        let mut inv = orig.clone();
        inv.invert_colors();
        assert!(inv.is_dirty());
        assert_eq!(inv.get_pixel(0, 0), Some(Color::rgba(245, 235, 225, 0)));
        assert_eq!(inv.get_pixel(1, 0), Some(Color::rgba(155, 105, 55, 128)));
        assert_eq!(inv.get_pixel(2, 0), Some(Color::rgba(0, 255, 128, 255)));
        assert_eq!(inv.get_pixel(0, 1), Some(Color::rgba(254, 253, 252, 64)));
        inv.invert_colors();
        assert_eq!(inv.as_rgba(), orig.as_rgba());
    }

    #[test]
    fn one_by_one_canvas_transforms_preserve_size_and_mark_dirty() {
        for transform in [
            ImageTransform::Rotate90Cw,
            ImageTransform::Rotate90Ccw,
            ImageTransform::Rotate180,
            ImageTransform::FlipHorizontal,
            ImageTransform::FlipVertical,
            ImageTransform::InvertColors,
        ] {
            let mut canvas = Canvas::from_rgba(1, 1, vec![12, 34, 56, 78]).unwrap();
            assert!(!canvas.is_dirty());
            canvas.apply_transform(transform);
            assert!(canvas.is_dirty());
            assert_eq!((canvas.width(), canvas.height()), (1, 1));
            let expected = if transform == ImageTransform::InvertColors {
                Color::rgba(243, 221, 199, 78)
            } else {
                Color::rgba(12, 34, 56, 78)
            };
            assert_eq!(canvas.get_pixel(0, 0), Some(expected));
        }
    }

    #[test]
    fn selection_buffer_apply_transform_handles_dimensions_and_alpha() {
        let orig = distinct_canvas(3, 2);
        let mut buf = SelectionBuffer::from_rgba(3, 2, orig.as_rgba().to_vec()).unwrap();

        buf.apply_transform(ImageTransform::Rotate90Cw);
        assert_eq!((buf.width(), buf.height()), (2, 3));
        assert_eq!(buf.get_pixel(1, 0), orig.get_pixel(0, 0));
        assert_eq!(buf.get_pixel(0, 2), orig.get_pixel(2, 1));

        buf.apply_transform(ImageTransform::Rotate90Ccw);
        assert_eq!((buf.width(), buf.height()), (3, 2));
        assert_eq!(buf.as_rgba(), orig.as_rgba());

        buf.apply_transform(ImageTransform::FlipHorizontal);
        assert_eq!(buf.get_pixel(2, 0), orig.get_pixel(0, 0));
        buf.apply_transform(ImageTransform::FlipHorizontal);
        assert_eq!(buf.as_rgba(), orig.as_rgba());

        buf.apply_transform(ImageTransform::FlipVertical);
        assert_eq!(buf.get_pixel(0, 1), orig.get_pixel(0, 0));
        buf.apply_transform(ImageTransform::FlipVertical);
        assert_eq!(buf.as_rgba(), orig.as_rgba());

        buf.apply_transform(ImageTransform::Rotate180);
        assert_eq!(buf.get_pixel(2, 1), orig.get_pixel(0, 0));
        buf.apply_transform(ImageTransform::Rotate180);
        assert_eq!(buf.as_rgba(), orig.as_rgba());

        buf.apply_transform(ImageTransform::InvertColors);
        let p0 = orig.get_pixel(0, 0).unwrap();
        assert_eq!(
            buf.get_pixel(0, 0),
            Some(Color::rgba(255 - p0.r, 255 - p0.g, 255 - p0.b, p0.a))
        );
    }

    #[test]
    fn invalid_buffer_dimensions_return_none() {
        assert_eq!(transform_rgba(0, 2, &[], ImageTransform::Rotate90Cw), None);
        assert_eq!(
            transform_rgba(2, 2, &[0_u8; 8], ImageTransform::InvertColors),
            None
        );
    }

    #[test]
    fn from_wire_or_kebab_accepts_both_spellings_and_rejects_unknown() {
        for (snake, kebab, expected) in [
            (
                "flip_horizontal",
                "flip-horizontal",
                ImageTransform::FlipHorizontal,
            ),
            (
                "flip_vertical",
                "flip-vertical",
                ImageTransform::FlipVertical,
            ),
            ("rotate_90_cw", "rotate-90-cw", ImageTransform::Rotate90Cw),
            (
                "rotate_90_ccw",
                "rotate-90-ccw",
                ImageTransform::Rotate90Ccw,
            ),
            ("rotate_180", "rotate-180", ImageTransform::Rotate180),
            (
                "invert_colors",
                "invert-colors",
                ImageTransform::InvertColors,
            ),
        ] {
            assert_eq!(ImageTransform::from_wire_or_kebab(snake), Some(expected));
            assert_eq!(ImageTransform::from_wire_or_kebab(kebab), Some(expected));
        }
        assert_eq!(ImageTransform::from_wire_or_kebab("unknown"), None);
        assert_eq!(ImageTransform::from_wire_or_kebab("rotate_90-cw"), None);
        assert_eq!(
            ImageTransform::from_wire_or_kebab("flip-horizontal_extra"),
            None
        );
    }
}
