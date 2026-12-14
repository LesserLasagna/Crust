# Technical Specification: WI-003 — Pure-Rust PNG Load and Save

- **Work Item**: [WI-003](../../factory/work-items/WI-003-png-io.md)
- **Crate**: `crust-core` (`crates/crust-core`)
- **Target Branch**: `feat/png-io`
- **Depends On**: `WI-002` (`Canvas`, `CanvasError`)
- **External Dependencies**: `png` (pure-Rust encoder/decoder)

## 1. Triage Summary

- **Affected crate**: `crust-core` (and root `deny.toml` + `Cargo.lock`).
- **External dependency**: `png` (e.g. `png = "0.17"`, or current latest crates.io release >= 7 days old, with default pure-Rust compression via `miniz_oxide` / `fdeflate` — zero C `zlib` build dependency inside `rust-devcontainer`).
- **`deny.toml` license considerations**:
  - `png` itself is dual-licensed `MIT OR Apache-2.0`.
  - Transitive compression/checksum crates (`miniz_oxide`, `fdeflate`, `crc32fast`, `simd-adler32`, `adler2`, `bitflags`) are mostly `MIT OR Apache-2.0`, except some crates carry `Zlib` (`MIT OR Zlib OR Apache-2.0` passes on `MIT`, while a `Zlib`-only crate requires `"Zlib"` in `deny.toml`).
  - **Rule for implementer**: Run `cargo deny --offline check bans licenses sources` inside `scripts/in-container`. Add `"Zlib"` (or any other permissive license strictly required by `cargo deny` output) to `deny.toml` `[licenses].allow` with a comment naming the crate(s) requiring it. Do not add unused licenses or copyleft licenses.
- **Lint & Gate constraints (`Cargo.lints.toml`)**:
  - `unsafe_code = "forbid"` (applies to `crust-core`; `png` is an external dependency).
  - `missing_docs = "warn"` + `# Errors` sections on every fallible `pub` method.
  - Zero `unwrap`/`expect`/`panic`/unchecked indexing `[i]` in non-test code; use `.get(..n)`, `chunks_exact`, and checked conversions.
  - Workspace line coverage floor: `>= 90%`.

## 2. Module Layout

- `crates/crust-core/src/io.rs`: `IoError` and `Canvas` PNG encode/decode methods (`to_png_bytes`, `save_png`, `from_png_bytes`, `load_png`).
- `crates/crust-core/src/lib.rs`: `pub mod io;` and `pub use io::IoError;`.

## 3. Public API Specification

### 3.1 `IoError` (`io.rs`)

```rust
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
```

Implementations on `IoError`:
- `std::fmt::Display` (clear human-readable messages for every variant).
- `std::error::Error` (`source()` returns `Some(err)` for `IoError::Io(err)` and `IoError::InvalidDimensions(err)`, `None` otherwise).
- `From<std::io::Error> for IoError` -> `IoError::Io(err)`.
- `From<CanvasError> for IoError` -> maps `BufferLengthMismatch { expected, actual }` to `IoError::InvalidBufferSize { expected, actual }` and dimension errors (`ZeroDimension`, `DimensionsOverflow`) to `IoError::InvalidDimensions(err)`.

Keeping `png` crate error types internal (`String` messages in `Decode`/`Encode`) prevents `png` version bumps from breaking `crust-core`'s public API.

### 3.2 `Canvas` PNG Methods (`io.rs`)

```rust
/// Maximum width or height accepted when decoding external PNG files,
/// guarding against crafted headers causing unbounded pre-decode allocations.
pub const MAX_PNG_DIMENSION: u32 = 16_384;

impl Canvas {
    /// Encodes the canvas as an 8-bit RGBA PNG byte vector.
    ///
    /// # Errors
    /// Returns [`IoError::InvalidBufferSize`] if internal pixel storage does
    /// not match `width * height * 4`, or [`IoError::Encode`] if the PNG
    /// encoder fails.
    pub fn to_png_bytes(&self) -> Result<Vec<u8>, IoError>;

    /// Encodes the canvas as PNG and writes it to `path`.
    ///
    /// Encoding completes in memory before opening `path`, so an encoding error
    /// never truncates an existing destination file.
    ///
    /// # Errors
    /// Returns [`IoError::Encode`] or [`IoError::InvalidBufferSize`] on encode
    /// failure, or [`IoError::Io`] if writing `path` fails.
    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<(), IoError>;

    /// Decodes a PNG byte slice and normalizes it into an RGBA8 [`Canvas`]
    /// with `is_dirty() == false`.
    ///
    /// Supports 8-bit and 16-bit (stripped to 8-bit) Grayscale, Grayscale+Alpha,
    /// RGB, RGBA, and Indexed/Palette PNG images (including `tRNS` transparency).
    ///
    /// # Errors
    /// Returns [`IoError::Decode`] for empty or malformed PNG data,
    /// [`IoError::InvalidDimensions`] for zero, overflowing, or oversized
    /// (`> MAX_PNG_DIMENSION`) dimensions, [`IoError::UnsupportedFormat`] for
    /// un-normalizable color formats, or [`IoError::InvalidBufferSize`] if the
    /// decoded frame buffer size does not match expected pixels.
    pub fn from_png_bytes(bytes: &[u8]) -> Result<Self, IoError>;

    /// Reads a PNG file from `path` and decodes it via [`Self::from_png_bytes`].
    ///
    /// # Errors
    /// Returns [`IoError::Io`] if reading `path` fails, or any error returned
    /// by [`Self::from_png_bytes`].
    pub fn load_png(path: impl AsRef<Path>) -> Result<Self, IoError>;
}
```

## 4. Behavioral Details, Invariants, and Edge Cases

### 4.1 Encoding (`to_png_bytes`, `save_png`)

1. Verify `self.as_rgba().len() == expected_rgba_len(self.width(), self.height())` (using checked `usize` arithmetic) before encoding; return `IoError::InvalidBufferSize` on mismatch.
2. Construct `png::Encoder::new(&mut out, self.width(), self.height())` with:
   - `ColorType::Rgba`
   - `BitDepth::Eight`
3. Call `write_header()`, `write_image_data(self.as_rgba())`, and `writer.finish()` (never drop errors silently), mapping `png::EncodingError` to `IoError::Encode(err.to_string())`.
4. `save_png` calls `let bytes = self.to_png_bytes()?;` and then `std::fs::write(path, &bytes)?;`. Note: `save_png` takes `&self` and does **not** clear `self.is_dirty()` automatically; callers (like `crust-app`) call `canvas.mark_clean()` after `save_png` succeeds.

### 4.2 Decoding (`from_png_bytes`, `load_png`)

1. If `bytes.is_empty()`, return `Err(IoError::Decode("empty PNG input".to_owned()))` immediately.
2. Configure `png::Decoder::new(std::io::Cursor::new(bytes))` with:
   `decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16)`.
   - `EXPAND` expands 1/2/4-bit grayscale to 8-bit, expands `Indexed` palette images to RGB or RGBA (when `tRNS` is present), and promotes `tRNS` chunks on grayscale/RGB to alpha.
   - `STRIP_16` down-converts 16-bit samples to 8-bit.
3. Read header via `let mut reader = decoder.read_info().map_err(|e| IoError::Decode(e.to_string()))?;`.
4. **Pre-allocation dimension validation**:
   - Inspect `reader.info().width` and `reader.info().height` **before** allocating the decode buffer:
     - If `width == 0 || height == 0`: return `IoError::InvalidDimensions(CanvasError::ZeroDimension { width, height })`.
     - If `width > MAX_PNG_DIMENSION || height > MAX_PNG_DIMENSION` or `width * height * 4` overflows `u32`/`usize`: return `IoError::InvalidDimensions(CanvasError::DimensionsOverflow { width, height })`.
5. Compute buffer size from `reader.output_buffer_size()` (or `Option<usize>` depending on `png` crate version; if `None` or `0`, return `IoError::InvalidDimensions` / `IoError::Decode`), allocate `vec![0_u8; buf_len]`, and call `reader.next_frame(&mut buf)`.
6. Slice the exact output frame via `let frame = buf.get(..info.buffer_size()).ok_or(...)?;` (never `buf[..n]`).
7. Verify `info.bit_depth == png::BitDepth::Eight`; otherwise return `Err(IoError::UnsupportedFormat(...))`.
8. Normalize `info.color_type` into tightly packed RGBA8 (`Vec<u8>` of length `width * height * 4`), validating `frame.len()` matches `pixel_count * channels`:
   - `ColorType::Rgba` (4 channels): copy `frame` directly.
   - `ColorType::Rgb` (3 channels): iterate `frame.chunks_exact(3)`, push `[r, g, b, 255]`.
   - `ColorType::GrayscaleAlpha` (2 channels): iterate `frame.chunks_exact(2)`, push `[l, l, l, a]`.
   - `ColorType::Grayscale` (1 channel): iterate `frame`, push `[l, l, l, 255]`.
   - `ColorType::Indexed` (or any other variant): return `Err(IoError::UnsupportedFormat(...))` (if `EXPAND` did not expand it).
9. Construct and return `Canvas::from_rgba(info.width, info.height, rgba).map_err(IoError::from)` (`is_dirty() == false`).

## 5. Required Unit & Integration Tests

Tests (in `crates/crust-core/src/io.rs` and/or `crates/crust-core/tests/png_io.rs`) must verify:

1. **RGBA8 Round-Trip**: encode non-trivial multi-color + transparent `Canvas` with `to_png_bytes`, decode with `from_png_bytes`, assert exact `width`, `height`, `as_rgba()`, and `is_dirty() == false`.
2. **File Save/Load Round-Trip**: `save_png` then `load_png` via a unique file in `std::env::temp_dir()` (cleaned up at end of test).
3. **Color-Type Normalization**: synthesize valid PNG bytes in tests using `png::Encoder` for:
   - `ColorType::Rgb` (8-bit) -> opaque alpha `255` added.
   - `ColorType::Grayscale` (8-bit) -> `[l, l, l, 255]`.
   - `ColorType::GrayscaleAlpha` (8-bit) -> `[l, l, l, a]`.
   - `ColorType::Indexed` (with `PLTE` and `tRNS`) -> exact expanded RGBA8.
   - 16-bit `ColorType::Rgba` (`BitDepth::Sixteen`) -> cleanly stripped to 8-bit RGBA8.
4. **Error Paths & Edge Cases**:
   - Empty slice `&[]` -> `Err(IoError::Decode(_))`.
   - Non-PNG / truncated PNG / corrupted CRC bytes -> `Err(IoError::Decode(_))`.
   - Crafted PNG IHDR with dimension `0` or `> MAX_PNG_DIMENSION` (e.g. `20_000 x 1`) -> `Err(IoError::InvalidDimensions(_))` without OOM.
   - `load_png` on missing path -> `Err(IoError::Io(_))`.
   - `save_png` to invalid/non-existent directory path -> `Err(IoError::Io(_))`.
   - `IoError` `Display` and `Error::source()` coverage across all variants (`Io`, `Decode`, `Encode`, `InvalidDimensions`, `UnsupportedFormat`, `InvalidBufferSize`).
