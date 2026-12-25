//! System image clipboard abstraction backed by bounded [`arboard`] / Wayland reads
//! with a headless no-op fallback.

#[cfg(not(target_arch = "wasm32"))]
use std::borrow::Cow;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Read;
#[cfg(not(target_arch = "wasm32"))]
use std::process::{Command, Stdio};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
use arboard::{Clipboard, Error as ArboardError, ImageData};
pub use crust_core::MAX_CANVAS_RGBA_BYTES;
use crust_core::{Canvas, SelectionBuffer, SelectionRect};

/// Maximum width or height accepted from the OS image clipboard (`16,384 px`).
pub const MAX_CLIPBOARD_DIM: u32 = 16_384;

/// Maximum encoded PNG payload size (`32 MiB`) buffered from an external clipboard stream.
pub const MAX_CLIPBOARD_PNG_BYTES: usize = 32 * 1024 * 1024;

#[cfg(not(target_arch = "wasm32"))]
const CLIPBOARD_READ_TIMEOUT: Duration = Duration::from_millis(500);

/// Abstraction over an RGBA8 image clipboard (OS clipboard in desktop builds, fake/no-op in tests).
pub trait ImageClipboard: std::fmt::Debug {
    /// Reads an RGBA8 image from the clipboard, returning `Ok(None)` when no image is present.
    ///
    /// # Errors
    /// Returns a human-readable error if the clipboard cannot be accessed, times out,
    /// exceeds size limits, or contains invalid image data.
    fn get_image(&mut self) -> Result<Option<SelectionBuffer>, String>;

    /// Writes `image` as an RGBA8 bitmap to the clipboard.
    ///
    /// # Errors
    /// Returns a human-readable error if the clipboard cannot be initialized or updated.
    fn set_image(&mut self, image: &SelectionBuffer) -> Result<(), String>;

    /// Reads plain UTF-8 text from the clipboard (used to keep text inputs working when
    /// `clipboard_shortcuts` is disabled on [`eframe::NativeOptions`]).
    ///
    /// # Errors
    /// Returns a human-readable error if the clipboard cannot be accessed or times out.
    fn get_text(&mut self) -> Result<Option<String>, String> {
        Ok(None)
    }
}

/// Headless no-op clipboard backend used by default in [`PaintApp`](crate::PaintApp)
/// and unit/GUI tests so automated runs never mutate the host OS clipboard.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopClipboard;

impl ImageClipboard for NoopClipboard {
    fn get_image(&mut self) -> Result<Option<SelectionBuffer>, String> {
        Ok(None)
    }

    fn set_image(&mut self, _image: &SelectionBuffer) -> Result<(), String> {
        Ok(())
    }
}

/// OS system clipboard backed by [`arboard::Clipboard`] and bounded Wayland reads,
/// lazily initialized and kept alive so clipboard ownership persists across pastes.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub struct ArboardClipboard {
    inner: Option<Clipboard>,
}

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Debug for ArboardClipboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArboardClipboard")
            .field("initialized", &self.inner.is_some())
            .finish()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl ArboardClipboard {
    fn clipboard_mut(&mut self) -> Result<&mut Clipboard, String> {
        if self.inner.is_none() {
            let created = Clipboard::new().map_err(|err| err.to_string())?;
            self.inner = Some(created);
        }
        self.inner
            .as_mut()
            .ok_or_else(|| "clipboard failed to initialize".to_owned())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl ImageClipboard for ArboardClipboard {
    fn get_image(&mut self) -> Result<Option<SelectionBuffer>, String> {
        if should_use_bounded_wayland_paste() {
            match run_bounded_wl_paste(CLIPBOARD_READ_TIMEOUT, MAX_CLIPBOARD_PNG_BYTES) {
                Ok(res) => return Ok(res),
                Err(WlPasteFailure::NotFound) => {}
                Err(WlPasteFailure::Other(msg)) => return Err(msg),
            }
        }
        run_with_timeout(CLIPBOARD_READ_TIMEOUT, || {
            let mut clip = Clipboard::new().map_err(|err| err.to_string())?;
            map_get_image_result(clip.get_image())
        })
    }

    fn set_image(&mut self, image: &SelectionBuffer) -> Result<(), String> {
        let clip = self.clipboard_mut()?;
        clip.set_image(buffer_to_image_data(image))
            .map_err(|err| err.to_string())
    }

    fn get_text(&mut self) -> Result<Option<String>, String> {
        run_with_timeout(CLIPBOARD_READ_TIMEOUT, || {
            let mut clip = Clipboard::new().map_err(|err| err.to_string())?;
            match clip.get_text() {
                Ok(text) => Ok(Some(text)),
                Err(ArboardError::ContentNotAvailable) => Ok(None),
                Err(err) => Err(err.to_string()),
            }
        })
    }
}

/// Validates projected canvas dimensions against renderer texture limits and RGBA memory budgets.
pub(crate) fn validate_canvas_budget(
    width: u32,
    height: u32,
    max_texture_side: Option<u32>,
) -> Result<(), &'static str> {
    if width == 0 || height == 0 {
        return Err("Paste failed: invalid zero image dimensions");
    }
    if max_texture_side.is_some_and(|limit| width > limit || height > limit) {
        return Err("Paste failed: image exceeds renderer texture limit");
    }
    let rgba_bytes = usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
        .and_then(|px| px.checked_mul(4));
    if rgba_bytes.is_none_or(|bytes| bytes > MAX_CANVAS_RGBA_BYTES) {
        return Err("Paste failed: canvas size exceeds memory budget");
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn buffer_to_image_data(image: &SelectionBuffer) -> ImageData<'_> {
    ImageData {
        width: usize::try_from(image.width()).unwrap_or(0),
        height: usize::try_from(image.height()).unwrap_or(0),
        bytes: Cow::Borrowed(image.as_rgba()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn image_data_to_buffer(image: ImageData<'_>) -> Result<SelectionBuffer, String> {
    let width = u32::try_from(image.width)
        .map_err(|_| "clipboard image width overflows 32 bits".to_owned())?;
    let height = u32::try_from(image.height)
        .map_err(|_| "clipboard image height overflows 32 bits".to_owned())?;
    if width == 0 || height == 0 || width > MAX_CLIPBOARD_DIM || height > MAX_CLIPBOARD_DIM {
        return Err(format!(
            "clipboard image dimensions {width}x{height} exceed supported bounds (1..={MAX_CLIPBOARD_DIM})"
        ));
    }
    validate_canvas_budget(width, height, None).map_err(str::to_owned)?;
    SelectionBuffer::from_rgba(width, height, image.bytes.into_owned())
        .map_err(|err| err.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn map_get_image_result(
    res: Result<ImageData<'_>, ArboardError>,
) -> Result<Option<SelectionBuffer>, String> {
    match res {
        Ok(data) => image_data_to_buffer(data).map(Some),
        Err(ArboardError::ContentNotAvailable) => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_limited_bytes<R: Read>(reader: R, max_bytes: usize) -> Result<Vec<u8>, String> {
    let limit = u64::try_from(max_bytes).unwrap_or(u64::MAX);
    crust_core::read_limited_bytes(reader, limit, 0).map_err(|err| {
        if err.kind() == std::io::ErrorKind::InvalidData {
            "clipboard image stream exceeds size limit".to_owned()
        } else {
            err.to_string()
        }
    })
}

/// Decodes a bounded RGBA8 PNG clipboard payload into a [`SelectionBuffer`].
///
/// Rejects empty streams, encoded payloads exceeding [`MAX_CLIPBOARD_PNG_BYTES`] (`32 MiB`),
/// decoded RGBA8 buffers exceeding [`MAX_CANVAS_RGBA_BYTES`] (`64 MiB`), and dimensions
/// outside `1..=MAX_CLIPBOARD_DIM` (`1..=16,384 px`).
///
/// # Errors
/// Returns a human-readable error if the payload is empty, exceeds byte or dimension limits,
/// or fails PNG decoding.
pub fn decode_bounded_clipboard_png(bytes: &[u8]) -> Result<SelectionBuffer, String> {
    if bytes.is_empty() {
        return Err("clipboard PNG stream is empty".to_owned());
    }
    if bytes.len() > MAX_CLIPBOARD_PNG_BYTES {
        return Err("clipboard image stream exceeds size limit".to_owned());
    }
    let canvas = Canvas::from_png_bytes_budgeted(bytes, MAX_CANVAS_RGBA_BYTES)
        .map_err(|err| err.to_string())?;
    if canvas.width() == 0
        || canvas.height() == 0
        || canvas.width() > MAX_CLIPBOARD_DIM
        || canvas.height() > MAX_CLIPBOARD_DIM
    {
        return Err("clipboard PNG dimensions exceed supported bounds".to_owned());
    }
    let full = SelectionRect::new(0, 0, canvas.width(), canvas.height())
        .ok_or_else(|| "clipboard PNG has zero dimensions".to_owned())?;
    canvas
        .copy_region(full)
        .ok_or_else(|| "clipboard PNG dimensions exceed buffer limits".to_owned())
}

/// Encodes a [`SelectionBuffer`] into RGBA8 PNG bytes suitable for clipboard writes.
///
/// # Errors
/// Returns a human-readable error if constructing the temporary canvas or encoding PNG fails.
pub fn encode_clipboard_png(image: &SelectionBuffer) -> Result<Vec<u8>, String> {
    let canvas = Canvas::from_rgba(image.width(), image.height(), image.as_rgba().to_vec())
        .map_err(|err| err.to_string())?;
    canvas.to_png_bytes().map_err(|err| err.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn read_bounded_png<R: Read>(reader: R, max_bytes: usize) -> Result<SelectionBuffer, String> {
    let bytes = read_limited_bytes(reader, max_bytes)?;
    decode_bounded_clipboard_png(&bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn run_with_timeout<T, F>(timeout: Duration, op: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let _ = tx.send(op());
    });
    match rx.recv_timeout(timeout) {
        Ok(res) => res,
        Err(mpsc::RecvTimeoutError::Timeout) => Err("clipboard read timed out".to_owned()),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err("clipboard worker exited".to_owned()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
enum WlPasteFailure {
    NotFound,
    Other(String),
}

#[cfg(not(target_arch = "wasm32"))]
fn should_use_bounded_wayland_paste() -> bool {
    cfg!(all(unix, not(target_os = "macos"))) && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

#[cfg(not(target_arch = "wasm32"))]
fn run_bounded_wl_paste(
    timeout: Duration,
    max_bytes: usize,
) -> Result<Option<SelectionBuffer>, WlPasteFailure> {
    let mut cmd = Command::new("wl-paste");
    cmd.args(["--no-newline", "--type", "image/png"]);
    run_png_command_with_timeout(cmd, timeout, max_bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn run_png_command_with_timeout(
    mut cmd: Command,
    timeout: Duration,
    max_bytes: usize,
) -> Result<Option<SelectionBuffer>, WlPasteFailure> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(WlPasteFailure::NotFound);
        }
        Err(err) => return Err(WlPasteFailure::Other(err.to_string())),
    };

    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(WlPasteFailure::Other("missing clipboard stdout".to_owned()));
    };
    let Some(stderr) = child.stderr.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(WlPasteFailure::Other("missing clipboard stderr".to_owned()));
    };

    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let out = read_limited_bytes(stdout, max_bytes);
        let err = read_limited_bytes(stderr, 4096).unwrap_or_default();
        let _ = tx.send((out, err));
    });

    let (bytes_res, stderr_bytes) = match rx.recv_timeout(timeout) {
        Ok(pair) => pair,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(WlPasteFailure::Other("clipboard read timed out".to_owned()));
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(WlPasteFailure::Other(
                "clipboard reader disconnected".to_owned(),
            ));
        }
    };

    let status = child
        .wait()
        .map_err(|err| WlPasteFailure::Other(err.to_string()))?;
    let bytes = bytes_res.map_err(WlPasteFailure::Other)?;

    if !status.success() && bytes.is_empty() {
        let stderr_text = String::from_utf8_lossy(&stderr_bytes);
        if stderr_text.contains("Nothing is copied")
            || stderr_text.contains("No suitable type")
            || stderr_text.trim().is_empty()
        {
            return Ok(None);
        }
        return Err(WlPasteFailure::Other("clipboard command failed".to_owned()));
    }

    if bytes.is_empty() {
        return Ok(None);
    }

    read_bounded_png(bytes.as_slice(), max_bytes)
        .map(Some)
        .map_err(WlPasteFailure::Other)
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_arch = "wasm32"))]
    use std::io::Cursor;

    #[cfg(not(target_arch = "wasm32"))]
    use crust_core::{Canvas, Color};

    #[cfg(not(target_arch = "wasm32"))]
    use super::{
        ArboardError, ImageData, WlPasteFailure, buffer_to_image_data, image_data_to_buffer,
        map_get_image_result, read_bounded_png, run_png_command_with_timeout, run_with_timeout,
    };
    use super::{
        ImageClipboard, MAX_CLIPBOARD_DIM, MAX_CLIPBOARD_PNG_BYTES, NoopClipboard, SelectionBuffer,
        decode_bounded_clipboard_png, encode_clipboard_png, validate_canvas_budget,
    };
    #[cfg(not(target_arch = "wasm32"))]
    use std::borrow::Cow;
    #[cfg(not(target_arch = "wasm32"))]
    use std::process::Command;
    #[cfg(not(target_arch = "wasm32"))]
    use std::thread;
    #[cfg(not(target_arch = "wasm32"))]
    use std::time::Duration;

    #[test]
    fn noop_clipboard_returns_none_and_accepts_writes() {
        let mut clip = NoopClipboard;
        let buf = SelectionBuffer::from_rgba(1, 1, vec![10, 20, 30, 255]).expect("valid 1x1 patch");
        assert_eq!(clip.get_image(), Ok(None));
        assert_eq!(clip.get_text(), Ok(None));
        assert_eq!(clip.set_image(&buf), Ok(()));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn buffer_round_trips_through_arboard_image_data() {
        let pixels = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let original = SelectionBuffer::from_rgba(2, 2, pixels).expect("valid 2x2 patch");
        let image_data = buffer_to_image_data(&original);
        assert_eq!(image_data.width, 2);
        assert_eq!(image_data.height, 2);

        let restored = image_data_to_buffer(image_data).expect("round-trip succeeds");
        assert_eq!(restored, original);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn image_data_to_buffer_rejects_zero_and_oversized_dimensions() {
        let zero = ImageData {
            width: 0,
            height: 2,
            bytes: Cow::Borrowed(&[]),
        };
        assert!(image_data_to_buffer(zero).is_err());

        let too_wide = ImageData {
            width: usize::try_from(MAX_CLIPBOARD_DIM).expect("fits usize") + 1,
            height: 1,
            bytes: Cow::Borrowed(&[]),
        };
        let err = image_data_to_buffer(too_wide).expect_err("oversized width must fail");
        assert!(
            err.contains("exceed supported bounds"),
            "unexpected error: {err}"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn image_data_to_buffer_rejects_mismatched_pixel_length() {
        let bad = ImageData {
            width: 2,
            height: 2,
            bytes: Cow::Borrowed(&[0; 8]),
        };
        assert!(image_data_to_buffer(bad).is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn map_get_image_result_handles_empty_and_backend_errors() {
        assert_eq!(
            map_get_image_result(Err(ArboardError::ContentNotAvailable)),
            Ok(None)
        );
        let err = map_get_image_result(Err(ArboardError::ClipboardNotSupported))
            .expect_err("unsupported error propagates");
        assert!(!err.is_empty());

        let ok = map_get_image_result(Ok(ImageData {
            width: 1,
            height: 1,
            bytes: Cow::Borrowed(&[1, 2, 3, 4]),
        }))
        .expect("valid image succeeds")
        .expect("returns Some buffer");
        assert_eq!(ok.as_rgba(), &[1, 2, 3, 4]);
    }

    #[test]
    fn validate_canvas_budget_enforces_texture_limit_and_byte_cap() {
        assert_eq!(validate_canvas_budget(800, 600, Some(8192)), Ok(()));
        let tex_err = validate_canvas_budget(9000, 600, Some(8192))
            .expect_err("exceeds renderer texture limit");
        assert!(tex_err.contains("texture limit"));

        let mem_err =
            validate_canvas_budget(5000, 5000, None).expect_err("100 MiB exceeds 64 MiB cap");
        assert!(mem_err.contains("memory budget"));
    }

    #[test]
    fn encode_and_decode_bounded_clipboard_png_round_trip_and_enforce_bounds() {
        let pixels = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ];
        let original = SelectionBuffer::from_rgba(2, 2, pixels).expect("valid 2x2 patch");
        let encoded = encode_clipboard_png(&original).expect("PNG encode succeeds");
        let decoded = decode_bounded_clipboard_png(&encoded).expect("valid PNG decodes");
        assert_eq!(decoded, original);

        let empty_err = decode_bounded_clipboard_png(&[]).expect_err("empty PNG must fail");
        assert!(empty_err.contains("empty"), "unexpected error: {empty_err}");

        let corrupt_err =
            decode_bounded_clipboard_png(b"not-a-png").expect_err("corrupt PNG must fail");
        assert!(!corrupt_err.is_empty());

        let too_large = vec![0_u8; MAX_CLIPBOARD_PNG_BYTES + 1];
        let size_err =
            decode_bounded_clipboard_png(&too_large).expect_err("oversized payload must fail");
        assert!(
            size_err.contains("size limit"),
            "unexpected error: {size_err}"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn decode_bounded_clipboard_png_rejects_dimensions_and_rgba_budget_over_limit() {
        let too_wide =
            Canvas::new(MAX_CLIPBOARD_DIM + 1, 1, Color::WHITE).expect("16385x1 canvas constructs");
        let wide_png = too_wide.to_png_bytes().expect("wide PNG encodes");
        let wide_err =
            decode_bounded_clipboard_png(&wide_png).expect_err("width > 16384 must fail");
        assert!(
            wide_err.contains("dimensions")
                || wide_err.contains("bounds")
                || wide_err.contains("limit"),
            "unexpected error: {wide_err}"
        );

        let mut budget_png = Canvas::new(2, 2, Color::BLACK)
            .expect("2x2 canvas")
            .to_png_bytes()
            .expect("2x2 PNG encodes");
        // Patch IHDR width/height to 4097x4096 (RGBA8 > 64 MiB) with valid CRC32.
        budget_png
            .get_mut(16..20)
            .expect("IHDR width slice")
            .copy_from_slice(&4097_u32.to_be_bytes());
        budget_png
            .get_mut(20..24)
            .expect("IHDR height slice")
            .copy_from_slice(&4096_u32.to_be_bytes());
        let mut crc: u32 = 0xFFFF_FFFF;
        for &byte in budget_png.get(12..29).expect("IHDR CRC payload") {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        budget_png
            .get_mut(29..33)
            .expect("IHDR CRC slice")
            .copy_from_slice(&(!crc).to_be_bytes());
        let budget_err =
            decode_bounded_clipboard_png(&budget_png).expect_err("RGBA8 > 64 MiB must fail");
        assert!(
            budget_err.contains("invalid PNG dimensions") && budget_err.contains("4097x4096"),
            "expected invalid PNG dimensions error for 4097x4096, got: {budget_err}"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn read_bounded_png_accepts_valid_png_and_rejects_oversized_stream() {
        let canvas = Canvas::new(2, 2, Color::RED).expect("2x2 canvas");
        let png = canvas.to_png_bytes().expect("png encode succeeds");

        let ok = read_bounded_png(Cursor::new(&png), 4096).expect("valid bounded PNG decodes");
        assert_eq!((ok.width(), ok.height()), (2, 2));
        assert_eq!(&ok.as_rgba()[0..4], &[255, 0, 0, 255]);

        let oversized = vec![0_u8; 64];
        let err = read_bounded_png(Cursor::new(oversized), 32)
            .expect_err("stream over byte cap must fail cleanly");
        assert!(err.contains("size limit"), "unexpected error: {err}");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn run_with_timeout_returns_error_on_stalled_operation() {
        let err = run_with_timeout::<(), _>(Duration::from_millis(20), || {
            thread::sleep(Duration::from_millis(200));
            Ok(())
        })
        .expect_err("stalled operation should time out");
        assert!(err.contains("timed out"), "unexpected error: {err}");
    }

    #[cfg(unix)]
    #[test]
    fn png_command_kills_stalled_process_on_timeout() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "exec sleep 5"]);
        let Err(WlPasteFailure::Other(msg)) =
            run_png_command_with_timeout(cmd, Duration::from_millis(30), 1024)
        else {
            panic!("expected stalled command timeout error");
        };
        assert!(
            msg.contains("timed out"),
            "unexpected timeout message: {msg}"
        );
    }
}
