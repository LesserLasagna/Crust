use crust_core::{Color, Point, SelectionBuffer, Tool};

use super::{select_rect, small_state};
use crate::clipboard::decode_bounded_clipboard_png;
use crate::state::{ClipboardSync, ShortcutCommand, WebClipboardIntent};

#[test]
fn web_clipboard_copy_queues_png_intent_and_fifo_ordering() {
    let mut state = small_state(4, 3);
    assert!(state.canvas.set_pixel(0, 0, Color::RED));
    assert!(state.canvas.set_pixel(3, 2, Color::BLUE));

    let full = state
        .canvas
        .copy_region(crust_core::SelectionRect::new(0, 0, 4, 3).unwrap())
        .unwrap();
    assert!(state.copy_to_web_clipboard(&full, "Copied canvas"));
    assert_eq!(state.clipboard.as_ref(), Some(&full));
    assert_eq!(state.clipboard_sync, ClipboardSync::Synced);
    assert_eq!(state.status_message, "Copied canvas");

    state.queue_web_clipboard_read();
    let patch = SelectionBuffer::from_rgba(1, 1, vec![0, 255, 0, 255]).unwrap();
    assert!(state.copy_to_web_clipboard(&patch, "Copied selection"));

    let Some(WebClipboardIntent::WritePng(first_png)) = state.take_web_clipboard_intent() else {
        panic!("expected first intent to be WritePng");
    };
    assert_eq!(decode_bounded_clipboard_png(&first_png).unwrap(), full);
    assert_eq!(
        state.take_web_clipboard_intent(),
        Some(WebClipboardIntent::ReadImage)
    );
    let Some(WebClipboardIntent::WritePng(second_png)) = state.take_web_clipboard_intent() else {
        panic!("expected third intent to be WritePng");
    };
    assert_eq!(decode_bounded_clipboard_png(&second_png).unwrap(), patch);
    assert_eq!(state.take_web_clipboard_intent(), None);
}

#[test]
fn web_clipboard_copy_error_preserves_in_app_buffer_and_sets_local_only() {
    let mut state = small_state(3, 3);
    let patch = SelectionBuffer::from_rgba(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();
    assert!(state.copy_to_web_clipboard(&patch, "Copied selection"));
    let _ = state.take_web_clipboard_intent();

    state.finish_web_clipboard_copy_error("NotAllowedError: Write permission denied");
    assert_eq!(state.clipboard.as_ref(), Some(&patch));
    assert_eq!(state.clipboard_sync, ClipboardSync::LocalOnly);
    assert_eq!(state.status_message, "Clipboard write denied (in-app only)");

    state.finish_web_clipboard_copy_error("Clipboard image write API is unavailable");
    assert_eq!(state.clipboard.as_ref(), Some(&patch));
    assert_eq!(state.clipboard_sync, ClipboardSync::LocalOnly);
    assert_eq!(
        state.status_message,
        "Clipboard write unavailable (in-app only)"
    );

    state.finish_web_clipboard_copy_ok();
    assert_eq!(state.clipboard_sync, ClipboardSync::Synced);
}

#[test]
fn web_clipboard_paste_bytes_expands_canvas_supports_escape_and_single_undo() {
    let mut state = small_state(4, 4);
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    state.set_secondary_color(Color::LIGHT_GRAY);
    state.canvas.mark_clean();

    let mut canvas = crust_core::Canvas::new(6, 5, Color::BLUE).unwrap();
    assert!(canvas.set_pixel(5, 4, Color::GREEN));
    let png = canvas.to_png_bytes().unwrap();

    state.finish_web_clipboard_paste_bytes(&png).unwrap();
    assert_eq!(state.tool, Tool::Select);
    assert_eq!(state.clipboard_sync, ClipboardSync::Synced);
    assert_eq!((state.canvas.width(), state.canvas.height()), (6, 5));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 0), Some(Color::LIGHT_GRAY));
    assert!(state.texture_dirty);

    // Escape discards paste and restores pre-paste 4x4 canvas with no undo entry.
    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert!(state.selection.is_none());
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 4));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
    assert!(!state.history.can_undo());

    // Paste again, commit with Enter, then Undo restores original 4x4 in one step.
    state.finish_web_clipboard_paste_bytes(&png).unwrap();
    state.handle_shortcut(ShortcutCommand::ConfirmSelection);
    assert_eq!((state.canvas.width(), state.canvas.height()), (6, 5));
    assert_eq!(state.canvas.get_pixel(5, 4), Some(Color::GREEN));
    assert_eq!(state.history.undo_len(), 1);
    assert!(state.undo());
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 4));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
}

#[test]
fn web_clipboard_paste_rejects_corrupt_empty_and_over_limit_without_mutation() {
    let mut state = small_state(4, 4);
    state.canvas.mark_clean();
    state.texture_dirty = false;
    state.set_max_texture_side(Some(8192));

    for bad in [&[][..], b"not-a-png"] {
        let err = state
            .finish_web_clipboard_paste_bytes(bad)
            .expect_err("invalid PNG must fail");
        assert!(err.starts_with("Paste failed:"), "unexpected error: {err}");
        assert_eq!(state.status_message, err);
        assert!(state.selection.is_none());
        assert!(state.clipboard.is_none());
        assert!(!state.canvas.is_dirty());
        assert!(!state.texture_dirty);
        assert!(!state.history.can_undo());
        assert_eq!((state.canvas.width(), state.canvas.height()), (4, 4));
    }

    let wide_png = crust_core::Canvas::new(9000, 1, Color::GREEN)
        .unwrap()
        .to_png_bytes()
        .unwrap();
    let tex_err = state
        .finish_web_clipboard_paste_bytes(&wide_png)
        .expect_err("image over renderer texture limit must fail");
    assert!(
        tex_err.contains("renderer texture limit"),
        "unexpected error: {tex_err}"
    );
    assert!(state.selection.is_none());
    assert!(!state.canvas.is_dirty());
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 4));
}

#[test]
fn web_clipboard_empty_and_error_fall_back_to_in_app_clipboard() {
    let mut state = small_state(6, 6);
    state.finish_web_clipboard_paste_empty();
    assert!(state.selection.is_none());
    assert_eq!(state.status_message, "Clipboard has no image");

    state.finish_web_clipboard_paste_error("NotAllowedError: Read permission denied");
    assert!(state.selection.is_none());
    assert_eq!(state.status_message, "Clipboard unavailable");

    let local = SelectionBuffer::from_rgba(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();
    assert!(state.copy_to_web_clipboard(&local, "Copied selection"));
    let _ = state.take_web_clipboard_intent();
    state.finish_web_clipboard_copy_error("NotAllowedError");

    state.finish_web_clipboard_paste_empty();
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 2, 2)));
    assert_eq!(state.status_message, "Pasted selection");
    state.cancel_selection_or_drag();

    state.finish_web_clipboard_paste_error("NotAllowedError: Read permission denied");
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 2, 2)));
    assert_eq!(state.status_message, "Pasted selection");
}

#[test]
fn web_clipboard_shortcuts_are_suppressed_while_modal_is_open() {
    let mut state = small_state(6, 6);
    select_rect(&mut state, Point::new(0, 0), Point::new(1, 1));
    state.open_new_modal();

    state.handle_shortcut(ShortcutCommand::Copy);
    state.handle_shortcut(ShortcutCommand::Cut);
    state.handle_shortcut(ShortcutCommand::Paste);
    assert_eq!(state.take_web_clipboard_intent(), None);
    assert!(state.clipboard.is_none());
    assert!(state.selection.is_some());
}
