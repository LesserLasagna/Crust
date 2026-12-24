//! Pure-Rust PNG encoding and decoding for [`Canvas`].

use std::fmt;
use std::fs::File;
use std::io::{Cursor, ErrorKind, Read};
use std::path::Path;

use crate::canvas::{Canvas, CanvasError};

/// Maximum width or height accepted when decoding external PNG files,
/// guarding against crafted headers causing unbounded pre-decode allocations.
pub const MAX_PNG_DIMENSION: u32 = 16_384;

/// Maximum encoded PNG file size (`64 MiB`) read from disk by [`Canvas::load_png`].
pub const MAX_PNG_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Maximum decoded RGBA8 buffer size (`64 MiB`, matching `4096 x 4096` pixels)
/// enforced by default in [`Canvas::from_png_bytes`] and [`Canvas::load_png`].
pub const MAX_CANVAS_RGBA_BYTES: usize = 64 * 1024 * 1024;

/// Errors returned when encoding, decoding, reading, or writing PNG images.
#[derive(Debug)]
pub enum IoError {
    /// Filesystem or stream I/O failure.
    Io(std::io::Error),
    /// PNG decoding failure (empty input, invalid signature, corrupt chunks, CRC mismatch).
    Decode(String),
    /// PNG encoding failure.
    Encode(String),
    /// Image dimensions are zero or exceed supported canvas bounds.
    InvalidDimensions(CanvasError),
    /// Pixel color type or bit depth cannot be normalized to RGBA8.
    UnsupportedFormat(String),
    /// Decoded or source pixel buffer size does not match image dimensions.
    InvalidBufferSize {
        /// Expected byte length.
        expected: usize,
        /// Actual byte length.
        actual: usize,
    },
}

impl fmt::Display for IoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "PNG I/O error: {err}"),
            Self::Decode(msg) => write!(f, "PNG decode error: {msg}"),
            Self::Encode(msg) => write!(f, "PNG encode error: {msg}"),
            Self::InvalidDimensions(err) => write!(f, "invalid PNG dimensions: {err}"),
            Self::UnsupportedFormat(msg) => write!(f, "unsupported PNG format: {msg}"),
            Self::InvalidBufferSize { expected, actual } => write!(
                f,
                "PNG pixel buffer length mismatch: expected {expected} bytes, got {actual}"
            ),
        }
    }
}

impl std::error::Error for IoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::InvalidDimensions(err) => Some(err),
            Self::Decode(_)
            | Self::Encode(_)
            | Self::UnsupportedFormat(_)
            | Self::InvalidBufferSize { .. } => None,
        }
    }
}

impl From<std::io::Error> for IoError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<CanvasError> for IoError {
    fn from(err: CanvasError) -> Self {
        match err {
            CanvasError::BufferLengthMismatch { expected, actual } => {
                Self::InvalidBufferSize { expected, actual }
            }
            CanvasError::ZeroDimension { .. } | CanvasError::DimensionsOverflow { .. } => {
                Self::InvalidDimensions(err)
            }
        }
    }
}

/// Computes `width * height` in `usize`, returning `InvalidDimensions` on zero or overflow.
fn checked_pixel_count(width: u32, height: u32) -> Result<usize, IoError> {
    if width == 0 || height == 0 {
        return Err(IoError::InvalidDimensions(CanvasError::ZeroDimension {
            width,
            height,
        }));
    }
    let w = usize::try_from(width).map_err(|_| {
        IoError::InvalidDimensions(CanvasError::DimensionsOverflow { width, height })
    })?;
    let h = usize::try_from(height).map_err(|_| {
        IoError::InvalidDimensions(CanvasError::DimensionsOverflow { width, height })
    })?;
    w.checked_mul(h).ok_or(IoError::InvalidDimensions(
        CanvasError::DimensionsOverflow { width, height },
    ))
}

/// Computes `width * height * 4` in `usize` (and validates `u32` byte-count range).
fn checked_rgba_len(width: u32, height: u32) -> Result<usize, IoError> {
    let pixels = checked_pixel_count(width, height)?;
    let bytes = pixels.checked_mul(4).ok_or(IoError::InvalidDimensions(
        CanvasError::DimensionsOverflow { width, height },
    ))?;
    if width
        .checked_mul(height)
        .and_then(|px| px.checked_mul(4))
        .is_none()
    {
        return Err(IoError::InvalidDimensions(
            CanvasError::DimensionsOverflow { width, height },
        ));
    }
    Ok(bytes)
}

/// Normalizes a decoded 8-bit PNG frame into tightly-packed RGBA8 bytes.
fn normalize_to_rgba8(
    color_type: png::ColorType,
    width: u32,
    height: u32,
    frame: &[u8],
) -> Result<Vec<u8>, IoError> {
    let pixel_count = checked_pixel_count(width, height)?;
    let channels: usize = match color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        png::ColorType::Indexed => {
            return Err(IoError::UnsupportedFormat(
                "indexed PNG color type could not be expanded".to_owned(),
            ));
        }
    };

    let expected_frame_len =
        pixel_count
            .checked_mul(channels)
            .ok_or(IoError::InvalidDimensions(
                CanvasError::DimensionsOverflow { width, height },
            ))?;
    if frame.len() != expected_frame_len {
        return Err(IoError::InvalidBufferSize {
            expected: expected_frame_len,
            actual: frame.len(),
        });
    }

    let rgba_len = checked_rgba_len(width, height)?;
    let mut rgba = Vec::with_capacity(rgba_len);

    match color_type {
        png::ColorType::Rgba => {
            rgba.extend_from_slice(frame);
        }
        png::ColorType::Rgb => {
            for &[r, g, b] in frame.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for &[l, a] in frame.as_chunks::<2>().0 {
                rgba.extend_from_slice(&[l, l, l, a]);
            }
        }
        png::ColorType::Grayscale => {
            for &l in frame {
                rgba.extend_from_slice(&[l, l, l, 255]);
            }
        }
        png::ColorType::Indexed => {}
    }

    Ok(rgba)
}

/// Builds an [`IoError::Io`] (`InvalidData`) for PNG inputs exceeding `max_bytes`.
fn oversized_png_file_error(max_bytes: u64) -> IoError {
    IoError::Io(std::io::Error::new(
        ErrorKind::InvalidData,
        format!("PNG file exceeds maximum supported size of {max_bytes} bytes"),
    ))
}

/// Reads at most `max_bytes` from `reader`, returning [`IoError::Io`] with
/// [`ErrorKind::InvalidData`] if more than `max_bytes` are available.
fn read_limited(reader: impl Read, max_bytes: u64) -> Result<Vec<u8>, IoError> {
    let mut bytes = Vec::new();
    reader
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    let actual = u64::try_from(bytes.len()).map_err(|_| oversized_png_file_error(max_bytes))?;
    if actual > max_bytes {
        return Err(oversized_png_file_error(max_bytes));
    }
    Ok(bytes)
}

/// Opens `path` and reads at most `max_bytes`, rejecting oversized regular files
/// from metadata before allocating and guarding growing/streaming inputs via `.take()`.
fn read_file_limited(path: &Path, max_bytes: u64) -> Result<Vec<u8>, IoError> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if meta.is_file() && meta.len() > max_bytes {
        return Err(oversized_png_file_error(max_bytes));
    }
    read_limited(file, max_bytes)
}

impl Canvas {
    /// Encodes the canvas as an 8-bit RGBA PNG byte vector.
    ///
    /// # Errors
    /// Returns [`IoError::InvalidBufferSize`] if internal pixel storage does
    /// not match `width * height * 4`, or [`IoError::Encode`] if the PNG
    /// encoder fails.
    pub fn to_png_bytes(&self) -> Result<Vec<u8>, IoError> {
        let width = self.width();
        let height = self.height();
        let expected = checked_rgba_len(width, height)?;
        let pixels = self.as_rgba();
        if pixels.len() != expected {
            return Err(IoError::InvalidBufferSize {
                expected,
                actual: pixels.len(),
            });
        }

        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder
                .write_header()
                .map_err(|err| IoError::Encode(err.to_string()))?;
            writer
                .write_image_data(pixels)
                .map_err(|err| IoError::Encode(err.to_string()))?;
            writer
                .finish()
                .map_err(|err| IoError::Encode(err.to_string()))?;
        }
        Ok(out)
    }

    /// Encodes the canvas as PNG and writes it to `path`.
    ///
    /// Encoding completes in memory before opening `path`, so an encoding error
    /// never truncates an existing destination file.
    ///
    /// # Errors
    /// Returns [`IoError::Encode`] or [`IoError::InvalidBufferSize`] on encode
    /// failure, or [`IoError::Io`] if writing `path` fails.
    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<(), IoError> {
        let bytes = self.to_png_bytes()?;
        std::fs::write(path, &bytes)?;
        Ok(())
    }

    /// Decodes a PNG byte slice and normalizes it into an RGBA8 [`Canvas`]
    /// with `is_dirty() == false`, enforcing [`MAX_CANVAS_RGBA_BYTES`] (`64 MiB`).
    ///
    /// Supports 8-bit and 16-bit (stripped to 8-bit) Grayscale, Grayscale+Alpha,
    /// RGB, RGBA, and Indexed/Palette PNG images (including `tRNS` transparency).
    /// Use [`Self::from_png_bytes_budgeted`] when an explicit custom RGBA byte
    /// budget is required.
    ///
    /// # Errors
    /// Returns [`IoError::Decode`] for empty or malformed PNG data,
    /// [`IoError::InvalidDimensions`] for zero, overflowing, oversized
    /// (`> MAX_PNG_DIMENSION`), or over-budget (`> MAX_CANVAS_RGBA_BYTES`)
    /// dimensions, [`IoError::UnsupportedFormat`] for un-normalizable color
    /// formats, or [`IoError::InvalidBufferSize`] if the decoded frame buffer
    /// size does not match expected pixels.
    pub fn from_png_bytes(bytes: &[u8]) -> Result<Self, IoError> {
        Self::from_png_bytes_budgeted(bytes, MAX_CANVAS_RGBA_BYTES)
    }

    /// Decodes a PNG byte slice into a [`Canvas`], rejecting images whose RGBA byte size
    /// exceeds `max_rgba_bytes` from header metadata before allocating frame buffers.
    ///
    /// # Errors
    /// Returns [`IoError::Decode`], [`IoError::InvalidDimensions`],
    /// [`IoError::UnsupportedFormat`], or [`IoError::InvalidBufferSize`].
    pub fn from_png_bytes_budgeted(bytes: &[u8], max_rgba_bytes: usize) -> Result<Self, IoError> {
        if bytes.is_empty() {
            return Err(IoError::Decode("empty PNG input".to_owned()));
        }

        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);

        let mut reader = decoder
            .read_info()
            .map_err(|err| IoError::Decode(err.to_string()))?;

        let width = reader.info().width;
        let height = reader.info().height;
        if width == 0 || height == 0 {
            return Err(IoError::InvalidDimensions(CanvasError::ZeroDimension {
                width,
                height,
            }));
        }
        if width > MAX_PNG_DIMENSION || height > MAX_PNG_DIMENSION {
            return Err(IoError::InvalidDimensions(
                CanvasError::DimensionsOverflow { width, height },
            ));
        }
        let rgba_len = checked_rgba_len(width, height)?;
        if rgba_len > max_rgba_bytes {
            return Err(IoError::InvalidDimensions(
                CanvasError::DimensionsOverflow { width, height },
            ));
        }

        let buf_len = reader
            .output_buffer_size()
            .ok_or(IoError::InvalidDimensions(
                CanvasError::DimensionsOverflow { width, height },
            ))?;
        if buf_len == 0 {
            return Err(IoError::Decode(
                "PNG decoded buffer size is zero".to_owned(),
            ));
        }

        let mut buf = vec![0_u8; buf_len];
        let info = reader
            .next_frame(&mut buf)
            .map_err(|err| IoError::Decode(err.to_string()))?;

        let frame = buf
            .get(..info.buffer_size())
            .ok_or_else(|| IoError::InvalidBufferSize {
                expected: info.buffer_size(),
                actual: buf.len(),
            })?;

        if info.bit_depth != png::BitDepth::Eight {
            return Err(IoError::UnsupportedFormat(format!(
                "unsupported bit depth: {:?}",
                info.bit_depth
            )));
        }

        let rgba = normalize_to_rgba8(info.color_type, info.width, info.height, frame)?;
        Self::from_rgba(info.width, info.height, rgba).map_err(IoError::from)
    }

    /// Reads a PNG file from `path` with a bounded [`MAX_PNG_FILE_BYTES`] (`64 MiB`)
    /// limit and decodes it via [`Self::from_png_bytes`] (enforcing
    /// [`MAX_CANVAS_RGBA_BYTES`] `64 MiB`).
    ///
    /// # Errors
    /// Returns [`IoError::Io`] if opening or reading `path` fails or if the file
    /// exceeds [`MAX_PNG_FILE_BYTES`] ([`ErrorKind::InvalidData`]), or any error
    /// returned by [`Self::from_png_bytes`].
    pub fn load_png(path: impl AsRef<Path>) -> Result<Self, IoError> {
        let bytes = read_file_limited(path.as_ref(), MAX_PNG_FILE_BYTES)?;
        Self::from_png_bytes(&bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs::File;
    use std::io::{Cursor, ErrorKind, Read};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{
        IoError, MAX_CANVAS_RGBA_BYTES, MAX_PNG_DIMENSION, MAX_PNG_FILE_BYTES, normalize_to_rgba8,
        read_file_limited, read_limited,
    };
    use crate::canvas::{Canvas, CanvasError};
    use crate::color::Color;

    fn encode_test_png(
        width: u32,
        height: u32,
        color_type: png::ColorType,
        bit_depth: png::BitDepth,
        data: &[u8],
        palette: Option<&[u8]>,
        trns: Option<&[u8]>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(color_type);
            encoder.set_depth(bit_depth);
            if let Some(pal) = palette {
                encoder.set_palette(pal);
            }
            if let Some(alpha) = trns {
                encoder.set_trns(alpha);
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(data).unwrap();
            writer.finish().unwrap();
        }
        out
    }

    fn unique_temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "crust_wi003_{name}_{}_{nanos}.png",
            std::process::id()
        ))
    }

    fn patch_ihdr_dimensions(png_bytes: &mut [u8], width: u32, height: u32) {
        // PNG signature (8) + IHDR len (4) + "IHDR" (4) = offset 16 for width, 20 for height.
        png_bytes[16..20].copy_from_slice(&width.to_be_bytes());
        png_bytes[20..24].copy_from_slice(&height.to_be_bytes());
        // Recompute CRC over "IHDR" + 13-byte IHDR data (bytes 12..29).
        let crc = crc32(&png_bytes[12..29]);
        png_bytes[29..33].copy_from_slice(&crc.to_be_bytes());
    }

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc: u32 = 0xFFFF_FFFF;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    #[test]
    fn rgba8_bytes_round_trip_and_clears_dirty() {
        let mut canvas = Canvas::new(3, 2, Color::TRANSPARENT).unwrap();
        canvas.set_pixel(0, 0, Color::RED);
        canvas.set_pixel(1, 0, Color::rgba(10, 20, 30, 128));
        canvas.set_pixel(2, 0, Color::BLUE);
        canvas.set_pixel(0, 1, Color::WHITE);
        canvas.set_pixel(2, 1, Color::BLACK);
        assert!(canvas.is_dirty());

        let encoded = canvas.to_png_bytes().unwrap();
        // Encoding does not alter source dirty flag
        assert!(canvas.is_dirty());

        let decoded = Canvas::from_png_bytes(&encoded).unwrap();
        assert!(!decoded.is_dirty());
        assert_eq!(decoded.width(), 3);
        assert_eq!(decoded.height(), 2);
        assert_eq!(decoded.as_rgba(), canvas.as_rgba());
    }

    #[test]
    fn save_and_load_file_round_trip_and_io_errors() {
        let mut canvas = Canvas::new(2, 2, Color::WHITE).unwrap();
        canvas.set_pixel(0, 0, Color::MAGENTA);
        canvas.set_pixel(1, 1, Color::CYAN);

        let path = unique_temp_path("round_trip");
        canvas.save_png(&path).unwrap();
        // save_png takes &self and leaves dirty unchanged
        assert!(canvas.is_dirty());

        let loaded = Canvas::load_png(&path).unwrap();
        assert!(!loaded.is_dirty());
        assert_eq!(loaded.as_rgba(), canvas.as_rgba());

        std::fs::remove_file(&path).unwrap();

        let missing = unique_temp_path("does_not_exist");
        assert!(matches!(Canvas::load_png(&missing), Err(IoError::Io(_))));

        let bad_dir = unique_temp_path("missing_parent_dir").join("nested.png");
        assert!(matches!(canvas.save_png(&bad_dir), Err(IoError::Io(_))));
    }

    #[test]
    fn normalizes_rgb_grayscale_grayscale_alpha_indexed_and_16bit() {
        // 1. RGB8 -> RGBA8 with alpha 255
        let rgb_png = encode_test_png(
            2,
            1,
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &[10, 20, 30, 40, 50, 60],
            None,
            None,
        );
        let rgb_canvas = Canvas::from_png_bytes(&rgb_png).unwrap();
        assert_eq!(rgb_canvas.get_pixel(0, 0), Some(Color::rgb(10, 20, 30)));
        assert_eq!(rgb_canvas.get_pixel(1, 0), Some(Color::rgb(40, 50, 60)));

        // 2. Grayscale8 -> [l, l, l, 255]
        let gray_png = encode_test_png(
            2,
            1,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &[0, 180],
            None,
            None,
        );
        let gray_canvas = Canvas::from_png_bytes(&gray_png).unwrap();
        assert_eq!(gray_canvas.get_pixel(0, 0), Some(Color::BLACK));
        assert_eq!(gray_canvas.get_pixel(1, 0), Some(Color::rgb(180, 180, 180)));

        // 3. GrayscaleAlpha8 -> [l, l, l, a]
        let ga_png = encode_test_png(
            2,
            1,
            png::ColorType::GrayscaleAlpha,
            png::BitDepth::Eight,
            &[50, 100, 200, 0],
            None,
            None,
        );
        let ga_canvas = Canvas::from_png_bytes(&ga_png).unwrap();
        assert_eq!(
            ga_canvas.get_pixel(0, 0),
            Some(Color::rgba(50, 50, 50, 100))
        );
        assert_eq!(
            ga_canvas.get_pixel(1, 0),
            Some(Color::rgba(200, 200, 200, 0))
        );

        // 4. Indexed with PLTE + tRNS
        let palette = [255, 0, 0, 0, 255, 0];
        let trns = [128, 255];
        let idx_png = encode_test_png(
            2,
            1,
            png::ColorType::Indexed,
            png::BitDepth::Eight,
            &[0, 1],
            Some(&palette),
            Some(&trns),
        );
        let idx_canvas = Canvas::from_png_bytes(&idx_png).unwrap();
        assert_eq!(
            idx_canvas.get_pixel(0, 0),
            Some(Color::rgba(255, 0, 0, 128))
        );
        assert_eq!(idx_canvas.get_pixel(1, 0), Some(Color::GREEN));

        // 5. 16-bit RGBA -> stripped to 8-bit
        let rgba16_data = [
            0xFF, 0xFF, 0x00, 0x00, 0x80, 0x80, 0xFF, 0xFF, // pixel 0
        ];
        let rgba16_png = encode_test_png(
            1,
            1,
            png::ColorType::Rgba,
            png::BitDepth::Sixteen,
            &rgba16_data,
            None,
            None,
        );
        let rgba16_canvas = Canvas::from_png_bytes(&rgba16_png).unwrap();
        assert_eq!(
            rgba16_canvas.get_pixel(0, 0),
            Some(Color::rgba(255, 0, 128, 255))
        );
    }

    #[test]
    fn decode_rejects_empty_corrupt_truncated_and_oversized_headers() {
        assert!(matches!(
            Canvas::from_png_bytes(&[]),
            Err(IoError::Decode(_))
        ));
        assert!(matches!(
            Canvas::from_png_bytes(b"not a png file"),
            Err(IoError::Decode(_))
        ));

        let valid = Canvas::new(2, 2, Color::RED)
            .unwrap()
            .to_png_bytes()
            .unwrap();
        let truncated = &valid[..valid.len() / 2];
        assert!(matches!(
            Canvas::from_png_bytes(truncated),
            Err(IoError::Decode(_))
        ));

        // Corrupt CRC in IHDR and IDAT chunks
        let mut bad_ihdr_crc = valid.clone();
        bad_ihdr_crc[30] ^= 0xFF;
        assert!(matches!(
            Canvas::from_png_bytes(&bad_ihdr_crc),
            Err(IoError::Decode(_))
        ));

        let mut bad_idat_crc = valid.clone();
        let idat_crc_byte = bad_idat_crc.len() - 13;
        bad_idat_crc[idat_crc_byte] ^= 0xFF;
        assert!(matches!(
            Canvas::from_png_bytes(&bad_idat_crc),
            Err(IoError::Decode(_))
        ));

        // Oversized header (> MAX_PNG_DIMENSION) rejected before allocation
        let mut oversized = valid.clone();
        patch_ihdr_dimensions(&mut oversized, MAX_PNG_DIMENSION + 1, 1);
        assert!(matches!(
            Canvas::from_png_bytes(&oversized),
            Err(IoError::InvalidDimensions(CanvasError::DimensionsOverflow {
                width,
                height: 1
            })) if width == MAX_PNG_DIMENSION + 1
        ));

        // Zero dimension header rejected
        let mut zero_dim = valid;
        patch_ihdr_dimensions(&mut zero_dim, 0, 2);
        assert!(matches!(
            Canvas::from_png_bytes(&zero_dim),
            Err(IoError::Decode(_) | IoError::InvalidDimensions(_))
        ));
    }

    #[test]
    fn io_error_display_source_from_and_normalization_errors() {
        let io_err = IoError::from(std::io::Error::new(std::io::ErrorKind::NotFound, "missing"));
        assert!(io_err.to_string().contains("I/O error"));
        assert!(io_err.source().is_some());

        let dec_err = IoError::Decode("bad header".to_owned());
        assert!(dec_err.to_string().contains("decode error"));
        assert!(dec_err.source().is_none());

        let enc_err = IoError::Encode("write failed".to_owned());
        assert!(enc_err.to_string().contains("encode error"));
        assert!(enc_err.source().is_none());

        let dim_err = IoError::from(CanvasError::ZeroDimension {
            width: 0,
            height: 1,
        });
        assert!(dim_err.to_string().contains("dimensions"));
        assert!(dim_err.source().is_some());

        let ovf_err = IoError::from(CanvasError::DimensionsOverflow {
            width: u32::MAX,
            height: 2,
        });
        assert!(matches!(ovf_err, IoError::InvalidDimensions(_)));

        let mismatch_err = IoError::from(CanvasError::BufferLengthMismatch {
            expected: 16,
            actual: 8,
        });
        assert!(mismatch_err.to_string().contains("16"));
        assert!(mismatch_err.source().is_none());

        let unsup_err = IoError::UnsupportedFormat("16-bit".to_owned());
        assert!(unsup_err.to_string().contains("unsupported PNG format"));
        assert!(unsup_err.source().is_none());

        assert!(matches!(
            normalize_to_rgba8(png::ColorType::Indexed, 1, 1, &[0]),
            Err(IoError::UnsupportedFormat(_))
        ));
        assert!(matches!(
            normalize_to_rgba8(png::ColorType::Rgb, 2, 1, &[0, 1, 2]),
            Err(IoError::InvalidBufferSize {
                expected: 6,
                actual: 3
            })
        ));
    }

    struct CountingRepeat {
        remaining: usize,
        read_calls_bytes: usize,
    }

    impl Read for CountingRepeat {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = buf.len().min(self.remaining);
            buf[..n].fill(0xAB);
            self.remaining -= n;
            self.read_calls_bytes += n;
            Ok(n)
        }
    }

    #[test]
    fn read_limited_accepts_exact_limit_and_stops_at_limit_plus_one() {
        let exact = vec![0x42_u8; 16];
        let got = read_limited(Cursor::new(&exact), 16).unwrap();
        assert_eq!(got, exact);

        let mut reader = CountingRepeat {
            remaining: 1024,
            read_calls_bytes: 0,
        };
        let err = read_limited(&mut reader, 16).unwrap_err();
        assert!(reader.read_calls_bytes <= 17);
        assert!(matches!(
            err,
            IoError::Io(ref io_err) if io_err.kind() == ErrorKind::InvalidData
        ));
        assert!(err.to_string().contains("16 bytes"));
        assert!(err.source().is_some());
    }

    #[test]
    fn load_png_rejects_oversized_file_and_rgba_budget_before_allocation() {
        let oversized_path = unique_temp_path("oversized_file");
        let file = File::create(&oversized_path).unwrap();
        file.set_len(MAX_PNG_FILE_BYTES + 1).unwrap();
        drop(file);

        let err = Canvas::load_png(&oversized_path).unwrap_err();
        std::fs::remove_file(&oversized_path).unwrap();
        assert!(matches!(
            err,
            IoError::Io(ref io_err) if io_err.kind() == ErrorKind::InvalidData
        ));
        assert!(
            err.to_string()
                .contains(&format!("{MAX_PNG_FILE_BYTES} bytes"))
        );

        let small_path = unique_temp_path("small_file");
        std::fs::write(&small_path, [0_u8; 17]).unwrap();
        let small_err = read_file_limited(&small_path, 16).unwrap_err();
        std::fs::remove_file(&small_path).unwrap();
        assert!(matches!(
            small_err,
            IoError::Io(ref io_err) if io_err.kind() == ErrorKind::InvalidData
        ));

        // Dimensions <= MAX_PNG_DIMENSION per side but > MAX_CANVAS_RGBA_BYTES (64 MiB).
        assert_eq!(MAX_CANVAS_RGBA_BYTES, 4096 * 4096 * 4);
        let valid = Canvas::new(2, 2, Color::RED)
            .unwrap()
            .to_png_bytes()
            .unwrap();
        let mut over_rgba = valid.clone();
        patch_ihdr_dimensions(&mut over_rgba, 4097, 4096);
        assert!(matches!(
            Canvas::from_png_bytes(&over_rgba),
            Err(IoError::InvalidDimensions(
                CanvasError::DimensionsOverflow {
                    width: 4097,
                    height: 4096
                }
            ))
        ));

        let mut max_square = valid;
        patch_ihdr_dimensions(&mut max_square, MAX_PNG_DIMENSION, MAX_PNG_DIMENSION);
        assert!(matches!(
            Canvas::from_png_bytes(&max_square),
            Err(IoError::InvalidDimensions(CanvasError::DimensionsOverflow {
                width,
                height
            })) if width == MAX_PNG_DIMENSION && height == MAX_PNG_DIMENSION
        ));

        let budget_path = unique_temp_path("over_rgba_budget");
        std::fs::write(&budget_path, &over_rgba).unwrap();
        let load_err = Canvas::load_png(&budget_path).unwrap_err();
        std::fs::remove_file(&budget_path).unwrap();
        assert!(matches!(
            load_err,
            IoError::InvalidDimensions(CanvasError::DimensionsOverflow {
                width: 4097,
                height: 4096
            })
        ));
    }
}
