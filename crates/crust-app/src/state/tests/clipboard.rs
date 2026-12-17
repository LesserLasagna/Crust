use std::cell::RefCell;
use std::rc::Rc;

use crust_core::{Canvas, Color, Point, SelectionBuffer, Tool};

use super::{select_rect, small_state};
use crate::clipboard::ImageClipboard;
use crate::state::{ClipboardSync, PaintAppState, ShortcutCommand};

#[derive(Debug, Clone)]
struct FakeClipboardState {
    next_get: Result<Option<SelectionBuffer>, String>,
    set_err: Option<String>,
    written: Vec<SelectionBuffer>,
}

impl Default for FakeClipboardState {
    fn default() -> Self {
        Self {
            next_get: Ok(None),
            set_err: None,
            written: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct SharedFakeClipboard(Rc<RefCell<FakeClipboardState>>);

impl SharedFakeClipboard {
    fn with_get(res: Result<Option<SelectionBuffer>, String>) -> Self {
        Self(Rc::new(RefCell::new(FakeClipboardState {
            next_get: res,
            ..FakeClipboardState::default()
        })))
    }

    fn written(&self) -> Vec<SelectionBuffer> {
        self.0.borrow().written.clone()
    }

    fn set_get_result(&self, res: Result<Option<SelectionBuffer>, String>) {
        self.0.borrow_mut().next_get = res;
    }

    fn set_write_error(&self, err: Option<String>) {
        self.0.borrow_mut().set_err = err;
    }
}

impl ImageClipboard for SharedFakeClipboard {
    fn get_image(&mut self) -> Result<Option<SelectionBuffer>, String> {
        self.0.borrow().next_get.clone()
    }

    fn set_image(&mut self, image: &SelectionBuffer) -> Result<(), String> {
        let mut inner = self.0.borrow_mut();
        if let Some(err) = &inner.set_err {
            return Err(err.clone());
        }
        inner.written.push(image.clone());
        inner.next_get = Ok(Some(image.clone()));
        Ok(())
    }
}

#[test]
fn copy_without_selection_copies_whole_canvas_to_system_clipboard() {
    let mut state = small_state(4, 3);
    assert!(state.canvas.set_pixel(0, 0, Color::RED));
    assert!(state.canvas.set_pixel(3, 2, Color::BLUE));
    let clip = SharedFakeClipboard::default();
    state.set_clipboard_backend(Box::new(clip.clone()));

    state.handle_shortcut(ShortcutCommand::Copy);

    assert_eq!(state.status_message, "Copied canvas");
    let written = clip.written();
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].width(), 4);
    assert_eq!(written[0].height(), 3);
    assert_eq!(state.clipboard.as_ref(), Some(&written[0]));
    assert_eq!(written[0].as_rgba()[0..4], [255, 0, 0, 255]);
    let last_px = (3 * 4 - 1) * 4;
    assert_eq!(written[0].as_rgba()[last_px..last_px + 4], [0, 0, 255, 255]);
}

#[test]
fn paste_external_oversized_image_expands_canvas_and_supports_escape_and_undo() {
    let mut state = small_state(4, 4);
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    state.set_secondary_color(Color::LIGHT_GRAY);

    let mut ext_pixels = vec![0_u8; 6 * 5 * 4];
    // Mark pixel (5, 4) green in the pasted 6x5 image.
    let target = (4 * 6 + 5) * 4;
    ext_pixels[target..target + 4].copy_from_slice(&[0, 255, 0, 255]);
    let external = SelectionBuffer::from_rgba(6, 5, ext_pixels).expect("valid 6x5 patch");
    let clip = SharedFakeClipboard::with_get(Ok(Some(external)));
    state.set_clipboard_backend(Box::new(clip));

    // Paste expands canvas to 6x5 filled with secondary_color and places a 6x5 floating patch.
    state.handle_shortcut(ShortcutCommand::Paste);
    assert_eq!(state.tool, Tool::Select);
    assert_eq!(state.canvas.width(), 6);
    assert_eq!(state.canvas.height(), 5);
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 0), Some(Color::LIGHT_GRAY));

    // Pressing Escape before commit discards the paste and restores original 4x4 canvas.
    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert!(state.selection.is_none());
    assert_eq!(state.canvas.width(), 4);
    assert_eq!(state.canvas.height(), 4);
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
    assert!(!state.history.can_undo());

    // Paste again, commit with Enter, verify pixel, then Undo restores 4x4 original in one step.
    state.handle_shortcut(ShortcutCommand::Paste);
    state.handle_shortcut(ShortcutCommand::ConfirmSelection);
    assert_eq!(state.canvas.width(), 6);
    assert_eq!(state.canvas.height(), 5);
    assert_eq!(state.canvas.get_pixel(5, 4), Some(Color::GREEN));
    assert!(state.undo());
    assert_eq!(state.canvas.width(), 4);
    assert_eq!(state.canvas.height(), 4);
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
}

#[test]
fn paste_falls_back_to_in_app_clipboard_when_system_clipboard_empty_or_errored() {
    let mut state = small_state(6, 6);
    assert!(state.canvas.set_pixel(0, 0, Color::BLUE));
    let clip = SharedFakeClipboard::default();
    state.set_clipboard_backend(Box::new(clip.clone()));

    // Empty system and empty in-app clipboard leaves canvas untouched.
    state.paste_selection();
    assert!(state.selection.is_none());
    assert_eq!(state.status_message, "Clipboard has no image");

    // Backend error without in-app clipboard reports unavailable.
    clip.set_get_result(Err("wayland compositor busy".to_owned()));
    state.paste_selection();
    assert!(state.selection.is_none());
    assert_eq!(state.status_message, "Clipboard unavailable");

    // Populate in-app clipboard while OS clipboard returns Ok(None) / Err(...): fallback works.
    let local = SelectionBuffer::from_rgba(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();
    state.clipboard = Some(local);
    clip.set_get_result(Ok(None));
    state.paste_selection();
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 2, 2)));
    state.cancel_selection_or_drag();

    clip.set_get_result(Err("wayland unavailable".to_owned()));
    state.paste_selection();
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 2, 2)));
}

#[test]
fn copy_keeps_in_app_clipboard_when_system_clipboard_fails() {
    let mut state = PaintAppState::with_canvas(Canvas::new(3, 3, Color::WHITE).unwrap());
    let clip = SharedFakeClipboard::default();
    clip.set_write_error(Some("broken pipe".to_owned()));
    state.set_clipboard_backend(Box::new(clip));

    state.copy_selection();
    assert!(state.clipboard.is_some());
    assert_eq!(state.clipboard_sync, ClipboardSync::LocalOnly);
    assert_eq!(state.status_message, "Copied canvas (in-app only)");
}

#[test]
fn paste_rejects_image_exceeding_renderer_texture_limit_without_mutating_canvas() {
    let mut state = small_state(4, 4);
    assert!(!state.canvas.is_dirty());
    state.set_max_texture_side(Some(8192));

    let wide = SelectionBuffer::from_rgba(9000, 10, [0, 255, 0, 255].repeat(90_000))
        .expect("valid 9000x10 patch");
    state.set_clipboard_backend(Box::new(SharedFakeClipboard::with_get(Ok(Some(wide)))));

    state.handle_shortcut(ShortcutCommand::Paste);
    assert!(state.selection.is_none());
    assert!(!state.canvas.is_dirty());
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 4));
    assert!(state.status_message.contains("renderer texture limit"));
}

#[test]
fn paste_rejects_combined_perpendicular_dimensions_exceeding_memory_budget() {
    let mut state = small_state(5000, 1);
    let tall =
        SelectionBuffer::from_rgba(1, 5000, [10, 20, 30, 255].repeat(5000)).expect("1x5000 patch");
    state.set_clipboard_backend(Box::new(SharedFakeClipboard::with_get(Ok(Some(tall)))));

    state.paste_selection();
    assert!(state.selection.is_none());
    assert_eq!((state.canvas.width(), state.canvas.height()), (5000, 1));
    assert!(state.status_message.contains("memory budget"));
}

#[test]
fn redo_with_empty_stack_preserves_expanded_paste_and_preview() {
    let mut state = small_state(4, 4);
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    let ext =
        SelectionBuffer::from_rgba(6, 5, [0, 255, 0, 255].repeat(30)).expect("valid 6x5 patch");
    state.set_clipboard_backend(Box::new(SharedFakeClipboard::with_get(Ok(Some(ext)))));

    state.handle_shortcut(ShortcutCommand::Paste);
    assert_eq!((state.canvas.width(), state.canvas.height()), (6, 5));
    let preview = state.display_rgba().to_vec();
    assert_eq!(preview.len(), 6 * 5 * 4);

    // Redo with empty stack is a no-op and preserves the floating expanded paste.
    assert!(!state.redo());
    assert!(state.selection.is_some());
    assert_eq!((state.canvas.width(), state.canvas.height()), (6, 5));
    assert_eq!(state.display_rgba(), preview.as_slice());

    // Escape afterward restores the original 4x4 canvas cleanly.
    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert!(state.selection.is_none());
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 4));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
}

#[test]
fn failed_cut_preserves_warning_and_pastes_local_cut_over_stale_os_image() {
    let mut state = small_state(6, 6);
    assert!(state.canvas.set_pixel(0, 0, Color::RED));
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    let stale_os =
        SelectionBuffer::from_rgba(2, 2, [0, 0, 255, 255].repeat(4)).expect("2x2 blue patch");
    let clip = SharedFakeClipboard::with_get(Ok(Some(stale_os)));
    clip.set_write_error(Some("broken pipe".to_owned()));
    state.set_clipboard_backend(Box::new(clip));

    select_rect(&mut state, Point::new(0, 0), Point::new(1, 1));
    state.cut_selection();
    assert_eq!(state.status_message, "Cut selection (in-app only)");
    assert_eq!(state.clipboard_sync, ClipboardSync::LocalOnly);

    // Paste must insert the locally retained RED cut pixels, not the stale BLUE OS image.
    state.paste_selection();
    state.handle_shortcut(ShortcutCommand::ConfirmSelection);
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
}

#[cfg(not(target_arch = "wasm32"))]
mod log_redaction_tests {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    use super::{ClipboardSync, SharedFakeClipboard, small_state};

    #[derive(Clone, Default)]
    struct LogBuffer(Arc<Mutex<Vec<u8>>>);

    struct BufferWriter(Arc<Mutex<Vec<u8>>>);

    impl Write for BufferWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .map_err(|_| std::io::Error::other("poisoned log mutex"))?
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuffer {
        type Writer = BufferWriter;

        fn make_writer(&'a self) -> Self::Writer {
            BufferWriter(Arc::clone(&self.0))
        }
    }

    #[test]
    fn clipboard_warnings_do_not_log_backend_error_strings() {
        let mut state = small_state(2, 2);
        let clip =
            SharedFakeClipboard::with_get(Err("SECRET_BACKEND_ERROR_TOKEN_98765".to_owned()));
        clip.set_write_error(Some("SECRET_BACKEND_ERROR_TOKEN_98765".to_owned()));
        state.set_clipboard_backend(Box::new(clip));

        let sink = LogBuffer::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(sink.clone())
            .with_ansi(false)
            .finish();
        let dispatch = tracing::Dispatch::new(subscriber);

        tracing::dispatcher::with_default(&dispatch, || {
            state.copy_selection();
            state.clipboard = None;
            state.clipboard_sync = ClipboardSync::Synced;
            state.paste_selection();
            let _ = state.read_clipboard_text();
        });

        let logs = String::from_utf8_lossy(&sink.0.lock().unwrap()).into_owned();
        assert!(logs.contains("clipboard write failed"), "logs={logs}");
        assert!(logs.contains("clipboard read failed"), "logs={logs}");
        assert!(
            !logs.contains("SECRET_BACKEND_ERROR_TOKEN_98765"),
            "logs leaked backend error string: {logs}"
        );
    }
}
