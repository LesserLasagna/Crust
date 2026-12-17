//! System image clipboard abstraction backed by [`arboard`] with a headless no-op fallback.

use std::borrow::Cow;

use arboard::{Clipboard, Error as ArboardError, ImageData};
use crust_core::SelectionBuffer;

/// Maximum width or height accepted from the OS image clipboard (`16,384 px`).
pub const MAX_CLIPBOARD_DIM: u32 = 16_384;

/// Abstraction over an RGBA8 image clipboard (OS clipboard in desktop builds, fake/no-op in tests).
pub trait ImageClipboard: std::fmt::Debug {
    /// Reads an RGBA8 image from the clipboard, returning `Ok(None)` when no image is present.
    ///
    /// # Errors
    /// Returns a human-readable error if the clipboard cannot be accessed or contains invalid image data.
    fn get_image(&mut self) -> Result<Option<SelectionBuffer>, String>;

    /// Writes `image` as an RGBA8 bitmap to the clipboard.
    ///
    /// # Errors
    /// Returns a human-readable error if the clipboard cannot be initialized or updated.
    fn set_image(&mut self, image: &SelectionBuffer) -> Result<(), String>;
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

/// OS system clipboard backed by [`arboard::Clipboard`], lazily initialized and kept alive
/// for the application lifetime so Wayland/X11 clipboard ownership persists across pastes.
#[derive(Default)]
pub struct ArboardClipboard {
    inner: Option<Clipboard>,
}

impl std::fmt::Debug for ArboardClipboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArboardClipboard")
            .field("initialized", &self.inner.is_some())
            .finish()
    }
}

impl ArboardClipboard {
    /// Creates a lazily initialized [`ArboardClipboard`].
    #[must_use]
    pub const fn new() -> Self {
        Self { inner: None }
    }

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

impl ImageClipboard for ArboardClipboard {
    fn get_image(&mut self) -> Result<Option<SelectionBuffer>, String> {
        let clip = self.clipboard_mut()?;
        map_get_image_result(clip.get_image())
    }

    fn set_image(&mut self, image: &SelectionBuffer) -> Result<(), String> {
        let clip = self.clipboard_mut()?;
        clip.set_image(buffer_to_image_data(image))
            .map_err(|err| err.to_string())
    }
}

fn buffer_to_image_data(image: &SelectionBuffer) -> ImageData<'_> {
    ImageData {
        width: usize::try_from(image.width()).unwrap_or(0),
        height: usize::try_from(image.height()).unwrap_or(0),
        bytes: Cow::Borrowed(image.as_rgba()),
    }
}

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
    SelectionBuffer::from_rgba(width, height, image.bytes.into_owned())
        .map_err(|err| err.to_string())
}

fn map_get_image_result(
    res: Result<ImageData<'_>, ArboardError>,
) -> Result<Option<SelectionBuffer>, String> {
    match res {
        Ok(data) => image_data_to_buffer(data).map(Some),
        Err(ArboardError::ContentNotAvailable) => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_clipboard_returns_none_and_accepts_writes() {
        let mut clip = NoopClipboard;
        let buf = SelectionBuffer::from_rgba(1, 1, vec![10, 20, 30, 255]).expect("valid 1x1 patch");
        assert_eq!(clip.get_image(), Ok(None));
        assert_eq!(clip.set_image(&buf), Ok(()));
    }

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

    #[test]
    fn image_data_to_buffer_rejects_mismatched_pixel_length() {
        let bad = ImageData {
            width: 2,
            height: 2,
            bytes: Cow::Borrowed(&[0; 8]),
        };
        assert!(image_data_to_buffer(bad).is_err());
    }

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
}
