use crust_core::{Canvas, Color, Point, SelectionBuffer, SelectionRect, Tool};

use super::{select_rect, small_state};
use crate::clipboard::{MAX_CLIPBOARD_PNG_BYTES, decode_bounded_clipboard_png};
use crate::state::web_clipboard::exceeds_clipboard_png_limit;
use crate::state::{
    ActiveModal, ClipboardSync, PointerButton, ShortcutCommand, WebClipboardIntent,
};

fn solid_png(w: u32, h: u32, color: Color) -> Vec<u8> {
    Canvas::new(w, h, color).unwrap().to_png_bytes().unwrap()
}

#[test]
fn web_clipboard_copy_queues_png_intent_and_fifo_ordering() {
    let mut state = small_state(4, 3);
    assert!(state.canvas.set_pixel(0, 0, Color::RED));
    assert!(state.canvas.set_pixel(3, 2, Color::BLUE));

    let full = state
        .canvas
        .copy_region(SelectionRect::new(0, 0, 4, 3).unwrap())
        .unwrap();
    assert!(state.copy_to_web_clipboard(&full, "Copied canvas"));
    assert_eq!(state.clipboard.as_ref(), Some(&full));
    // Remains LocalOnly until the async browser write succeeds.
    assert_eq!(state.clipboard_sync, ClipboardSync::LocalOnly);
    assert_eq!(state.status_message, "Copied canvas");

    state.queue_web_clipboard_read();
    let patch = SelectionBuffer::from_rgba(1, 1, vec![0, 255, 0, 255]).unwrap();
    assert!(state.copy_to_web_clipboard(&patch, "Copied selection"));

    let Some(WebClipboardIntent::WritePng {
        seq: first_seq,
        bytes: first_png,
    }) = state.take_web_clipboard_intent()
    else {
        panic!("expected first intent to be WritePng");
    };
    assert_eq!(first_seq, 1);
    assert_eq!(decode_bounded_clipboard_png(&first_png).unwrap(), full);
    assert_eq!(
        state.take_web_clipboard_intent(),
        Some(WebClipboardIntent::ReadImage { seq: 1, doc_gen: 0 })
    );
    let Some(WebClipboardIntent::WritePng {
        seq: second_seq,
        bytes: second_png,
    }) = state.take_web_clipboard_intent()
    else {
        panic!("expected third intent to be WritePng");
    };
    assert_eq!(second_seq, 2);
    assert_eq!(decode_bounded_clipboard_png(&second_png).unwrap(), patch);
    assert_eq!(state.take_web_clipboard_intent(), None);

    // Completing only the latest write transitions to Synced.
    state.finish_web_clipboard_copy_ok(second_seq);
    assert_eq!(state.clipboard_sync, ClipboardSync::Synced);
}

#[test]
fn web_clipboard_png_limit_and_pending_write_precedence() {
    assert!(!exceeds_clipboard_png_limit(MAX_CLIPBOARD_PNG_BYTES));
    assert!(exceeds_clipboard_png_limit(MAX_CLIPBOARD_PNG_BYTES + 1));

    let mut state = small_state(4, 4);
    let patch = SelectionBuffer::from_rgba(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();

    // Even before the browser write resolves, app-initiated Paste prefers local cut pixels.
    assert!(!state.prefers_local_web_clipboard());
    assert!(state.copy_to_web_clipboard(&patch, "Cut selection"));
    let Some(WebClipboardIntent::WritePng { seq, .. }) = state.take_web_clipboard_intent() else {
        panic!("expected WritePng");
    };
    assert_eq!(state.clipboard_sync, ClipboardSync::LocalOnly);
    assert!(state.prefers_local_web_clipboard());
    state.paste_web_selection();
    assert_eq!(state.take_web_clipboard_intent(), None);
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 2, 2)));
    assert_eq!(state.status_message, "Pasted selection");

    // Once the write confirms, Synced is restored and Paste queues ReadImage.
    state.cancel_selection_or_drag();
    state.finish_web_clipboard_copy_ok(seq);
    assert_eq!(state.clipboard_sync, ClipboardSync::Synced);
    assert!(!state.prefers_local_web_clipboard());
    state.paste_web_selection();
    assert!(matches!(
        state.take_web_clipboard_intent(),
        Some(WebClipboardIntent::ReadImage { .. })
    ));
}

#[test]
fn web_clipboard_copy_error_preserves_in_app_buffer_and_ignores_stale_seq() {
    let mut state = small_state(3, 3);
    let first = SelectionBuffer::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap();
    let second = SelectionBuffer::from_rgba(2, 2, [0, 255, 0, 255].repeat(4)).unwrap();
    assert!(state.copy_to_web_clipboard(&first, "Copied selection"));
    let Some(WebClipboardIntent::WritePng { seq: seq1, .. }) = state.take_web_clipboard_intent()
    else {
        panic!("expected WritePng");
    };
    assert!(state.copy_to_web_clipboard(&second, "Copied selection"));
    let Some(WebClipboardIntent::WritePng { seq: seq2, .. }) = state.take_web_clipboard_intent()
    else {
        panic!("expected WritePng");
    };

    // Stale failure for seq1 must not overwrite newer seq2 status or downgrade it after ok.
    state.finish_web_clipboard_copy_ok(seq2);
    assert_eq!(state.clipboard_sync, ClipboardSync::Synced);
    state.finish_web_clipboard_copy_error(seq1, "NotAllowedError: Write permission denied");
    assert_eq!(state.clipboard_sync, ClipboardSync::Synced);
    assert_eq!(state.status_message, "Copied selection");

    // Current failure for seq2 sets LocalOnly and preserves in-app buffer.
    state.finish_web_clipboard_copy_error(seq2, "NotAllowedError: Write permission denied");
    assert_eq!(state.clipboard.as_ref(), Some(&second));
    assert_eq!(state.clipboard_sync, ClipboardSync::LocalOnly);
    assert_eq!(state.status_message, "Clipboard write denied (in-app only)");

    // Stale ok for seq1 must not flip seq2 back to Synced.
    state.finish_web_clipboard_copy_ok(seq1);
    assert_eq!(state.clipboard_sync, ClipboardSync::LocalOnly);

    state.finish_web_clipboard_copy_error(seq2, "Clipboard image write API is unavailable");
    assert_eq!(
        state.status_message,
        "Clipboard write unavailable (in-app only)"
    );

    state.finish_web_clipboard_copy_ok(seq2);
    assert_eq!(state.clipboard_sync, ClipboardSync::Synced);
}

#[test]
fn web_clipboard_local_cut_precedence_vs_external_paste_event() {
    let mut state = small_state(6, 6);
    assert!(state.canvas.set_pixel(0, 0, Color::RED));
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    let local_cut = SelectionBuffer::from_rgba(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();
    assert!(state.copy_to_web_clipboard(&local_cut, "Cut selection"));
    let Some(WebClipboardIntent::WritePng { seq, .. }) = state.take_web_clipboard_intent() else {
        panic!("expected WritePng");
    };
    state.finish_web_clipboard_copy_error(seq, "NotAllowedError");
    assert!(state.prefers_local_web_clipboard());

    // App-initiated paste prefers the locally retained buffer without queuing ReadImage.
    state.paste_web_selection();
    assert_eq!(state.take_web_clipboard_intent(), None);
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 2, 2)));
    assert_eq!(state.status_message, "Pasted selection");
    state.cancel_selection_or_drag();

    // Direct external browser paste event still applies and restores Synced state.
    let external_png = solid_png(3, 2, Color::BLUE);
    let doc_gen = state.document_generation;
    state
        .finish_web_clipboard_paste_bytes(None, doc_gen, &external_png)
        .unwrap();
    assert_eq!(state.clipboard_sync, ClipboardSync::Synced);
    assert!(!state.prefers_local_web_clipboard());
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 3, 2)));
}

#[test]
fn web_clipboard_paste_bytes_expands_canvas_supports_escape_and_single_undo() {
    let mut state = small_state(4, 4);
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    state.set_secondary_color(Color::LIGHT_GRAY);
    state.canvas.mark_clean();

    let mut canvas = Canvas::new(6, 5, Color::BLUE).unwrap();
    assert!(canvas.set_pixel(5, 4, Color::GREEN));
    let png = canvas.to_png_bytes().unwrap();
    let doc_gen = state.document_generation;

    state
        .finish_web_clipboard_paste_bytes(None, doc_gen, &png)
        .unwrap();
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
    state
        .finish_web_clipboard_paste_bytes(None, doc_gen, &png)
        .unwrap();
    state.handle_shortcut(ShortcutCommand::ConfirmSelection);
    assert_eq!((state.canvas.width(), state.canvas.height()), (6, 5));
    assert_eq!(state.canvas.get_pixel(5, 4), Some(Color::GREEN));
    assert_eq!(state.history.undo_len(), 1);
    assert!(state.undo());
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 4));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
}

#[test]
fn web_clipboard_paste_rejected_never_falls_back_or_commits_floating_selection() {
    let mut state = small_state(6, 6);
    let local = SelectionBuffer::from_rgba(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();
    state.clipboard = Some(local.clone());
    state.place_pasted_patch(local.clone(), None).unwrap();
    let history_before = state.history.undo_len();
    let selection_before = state.selection.clone();
    let doc_gen = state.document_generation;

    state.finish_web_clipboard_paste_rejected(None, doc_gen, "unsupported clipboard image format");
    assert_eq!(
        state.status_message,
        "Paste failed: unsupported clipboard image format"
    );
    assert_eq!(state.selection, selection_before);
    assert_eq!(state.history.undo_len(), history_before);
    assert_eq!(state.clipboard.as_ref(), Some(&local));
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::WHITE));
}

#[test]
fn web_clipboard_discards_superseded_seq_and_stale_document_generation() {
    let mut state = small_state(4, 4);
    let png_red = solid_png(2, 2, Color::RED);
    let png_blue = solid_png(3, 3, Color::BLUE);

    state.queue_web_clipboard_read();
    let Some(WebClipboardIntent::ReadImage {
        seq: seq1,
        doc_gen: gen0,
    }) = state.take_web_clipboard_intent()
    else {
        panic!("expected ReadImage");
    };
    state.queue_web_clipboard_read();
    let Some(WebClipboardIntent::ReadImage { seq: seq2, .. }) = state.take_web_clipboard_intent()
    else {
        panic!("expected ReadImage");
    };

    // Superseded seq1 must be ignored.
    state
        .finish_web_clipboard_paste_bytes(Some(seq1), gen0, &png_red)
        .unwrap();
    assert!(state.selection.is_none());
    assert!(state.clipboard.is_none());

    // A direct browser paste event supersedes pending seq2.
    state
        .finish_web_clipboard_paste_bytes(None, gen0, &png_blue)
        .unwrap();
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 3, 3)));
    state.cancel_selection_or_drag();
    state
        .finish_web_clipboard_paste_bytes(Some(seq2), gen0, &png_red)
        .unwrap();
    assert!(state.selection.is_none());

    // Replacing document via New Canvas bumps document_generation and discards stale paste.
    state.queue_web_clipboard_read();
    let Some(WebClipboardIntent::ReadImage { seq: seq3, .. }) = state.take_web_clipboard_intent()
    else {
        panic!("expected ReadImage");
    };
    state.open_new_modal();
    if let ActiveModal::NewCanvas {
        width_text,
        height_text,
        ..
    } = &mut state.modal
    {
        "5".clone_into(width_text);
        "5".clone_into(height_text);
    }
    state.confirm_new_canvas();
    assert_eq!(state.document_generation, gen0 + 1);
    state
        .finish_web_clipboard_paste_bytes(Some(seq3), gen0, &png_red)
        .unwrap();
    state.finish_web_clipboard_paste_rejected(Some(seq3), gen0, "stale");
    state.finish_web_clipboard_paste_empty(Some(seq3), gen0);
    state.finish_web_clipboard_paste_error(Some(seq3), gen0, "stale");
    assert!(state.selection.is_none());
    assert_eq!(state.status_message, "Created 5x5 canvas");

    // Replacing document via open_png_bytes also bumps document_generation.
    let gen_before_open = state.document_generation;
    state.open_png_bytes("next.png", &png_blue).unwrap();
    assert_eq!(state.document_generation, gen_before_open + 1);
}

#[test]
fn web_clipboard_paste_rejects_corrupt_empty_and_over_limit_without_mutation() {
    let mut state = small_state(4, 4);
    state.canvas.mark_clean();
    state.texture_dirty = false;
    state.set_max_texture_side(Some(8192));
    let doc_gen = state.document_generation;

    for bad in [&[][..], b"not-a-png"] {
        let err = state
            .finish_web_clipboard_paste_bytes(None, doc_gen, bad)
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

    let wide_png = solid_png(9000, 1, Color::GREEN);
    let local_cut = SelectionBuffer::from_rgba(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();
    state.clipboard = Some(local_cut.clone());
    state.clipboard_sync = ClipboardSync::LocalOnly;
    let tex_err = state
        .finish_web_clipboard_paste_bytes(None, doc_gen, &wide_png)
        .expect_err("image over renderer texture limit must fail");
    assert!(
        tex_err.contains("renderer texture limit"),
        "unexpected error: {tex_err}"
    );
    assert!(state.selection.is_none());
    assert!(!state.canvas.is_dirty());
    assert_eq!((state.canvas.width(), state.canvas.height()), (4, 4));
    // Failed placement must preserve retained local cut pixels and LocalOnly state.
    assert_eq!(state.clipboard.as_ref(), Some(&local_cut));
    assert_eq!(state.clipboard_sync, ClipboardSync::LocalOnly);
}

#[test]
fn web_clipboard_local_paste_is_suppressed_while_text_entry_is_active() {
    let mut state = small_state(6, 6);
    let local = SelectionBuffer::from_rgba(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();
    state.clipboard = Some(local.clone());
    state.clipboard_sync = ClipboardSync::LocalOnly;
    state.set_tool(Tool::Text);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.end_stroke();
    state.set_text_entry_text("HI");
    assert!(state.text_entry.is_some());
    let history_before = state.history.undo_len();

    state.paste_web_selection();
    assert_eq!(state.take_web_clipboard_intent(), None);
    assert!(state.selection.is_none());
    assert!(state.text_entry.is_some());
    assert_eq!(state.history.undo_len(), history_before);
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::WHITE));
    assert_eq!(state.clipboard.as_ref(), Some(&local));
}

#[test]
fn web_clipboard_empty_and_error_fall_back_to_in_app_clipboard() {
    let mut state = small_state(6, 6);
    let doc_gen = state.document_generation;
    state.finish_web_clipboard_paste_empty(None, doc_gen);
    assert!(state.selection.is_none());
    assert_eq!(state.status_message, "Clipboard has no image");

    state.finish_web_clipboard_paste_error(None, doc_gen, "NotAllowedError: Read denied");
    assert!(state.selection.is_none());
    assert_eq!(state.status_message, "Clipboard unavailable");

    let local = SelectionBuffer::from_rgba(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();
    assert!(state.copy_to_web_clipboard(&local, "Copied selection"));
    let Some(WebClipboardIntent::WritePng { seq, .. }) = state.take_web_clipboard_intent() else {
        panic!("expected WritePng");
    };
    state.finish_web_clipboard_copy_error(seq, "NotAllowedError");

    state.finish_web_clipboard_paste_empty(None, doc_gen);
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 2, 2)));
    assert_eq!(state.status_message, "Pasted selection");
    state.cancel_selection_or_drag();

    state.finish_web_clipboard_paste_error(None, doc_gen, "NotAllowedError: Read denied");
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

#[test]
fn web_edit_paste_after_copy_falls_back_to_in_app_buffer_with_single_undo() {
    let mut state = small_state(6, 6);
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    assert!(state.canvas.set_pixel(2, 2, Color::BLUE));
    select_rect(&mut state, Point::new(1, 1), Point::new(2, 2));

    let copied = state
        .canvas
        .copy_region(SelectionRect::new(1, 1, 2, 2).unwrap())
        .unwrap();
    assert!(state.copy_to_web_clipboard(&copied, "Copied selection"));
    let Some(WebClipboardIntent::WritePng { seq, .. }) = state.take_web_clipboard_intent() else {
        panic!("expected WritePng");
    };

    // 1. LocalOnly (before write completes): paste_web_selection pastes immediately at (0,0).
    state.paste_web_selection();
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 2, 2)));
    assert_eq!(state.status_message, "Pasted selection");
    state.commit_floating_selection();
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::BLUE));
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(state.history_state_title(state.history.cursor()), "Paste");
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::WHITE));

    // 2. Synced + ReadImage denied: falls back to in-app clipboard and commits one "Paste" step.
    state.finish_web_clipboard_copy_ok(seq);
    state.paste_web_selection();
    let Some(WebClipboardIntent::ReadImage {
        seq: read_seq,
        doc_gen,
    }) = state.take_web_clipboard_intent()
    else {
        panic!("expected ReadImage");
    };
    state.finish_web_clipboard_paste_error(Some(read_seq), doc_gen, "NotAllowedError: denied");
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 2, 2)));
    assert_eq!(state.status_message, "Pasted selection");
    state.commit_floating_selection();
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(state.history_state_title(state.history.cursor()), "Paste");
}
