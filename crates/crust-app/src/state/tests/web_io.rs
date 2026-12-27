use std::path::PathBuf;

use crust_core::{Canvas, Color, Point, Tool};

use super::small_state;
use crate::state::persistence::normalize_web_filename;
use crate::state::{ActiveModal, PendingAction, PointerButton, WebFileIntent};

fn sample_png(w: u32, h: u32, fill: Color) -> Vec<u8> {
    let mut canvas = Canvas::new(w, h, fill).unwrap();
    canvas.set_pixel(0, 0, Color::RED);
    canvas.to_png_bytes().unwrap()
}

fn dirty_state() -> crate::state::PaintAppState {
    let mut state = small_state(4, 4);
    state.set_tool(Tool::Pencil);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.end_stroke();
    assert!(state.canvas.is_dirty());
    state
}

#[test]
fn web_filename_normalization_strips_dirs_and_enforces_png_extension() {
    assert_eq!(normalize_web_filename(""), "untitled.png");
    assert_eq!(normalize_web_filename("   "), "untitled.png");
    assert_eq!(normalize_web_filename(".png"), "untitled.png");
    assert_eq!(normalize_web_filename("/tmp/my sketch"), "my sketch.png");
    assert_eq!(normalize_web_filename("C:\\art\\sprite.PNG"), "sprite.PNG");
    assert_eq!(normalize_web_filename("icon.png"), "icon.png");
}

#[test]
fn open_png_bytes_loads_valid_image_clears_history_and_rejects_corrupt_bytes() {
    let mut state = dirty_state();
    assert!(state.history.can_undo());

    let png = sample_png(5, 3, Color::BLUE);
    state
        .open_png_bytes("/home/user/pixel_art.png", &png)
        .unwrap();

    assert_eq!(state.canvas.width(), 5);
    assert_eq!(state.canvas.height(), 3);
    assert!(!state.canvas.is_dirty());
    assert!(!state.history.can_undo());
    assert_eq!(state.active_path, Some(PathBuf::from("pixel_art.png")));
    assert_eq!(state.document_name(), "pixel_art.png");
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.status_message, "Opened pixel_art.png (5x3)");
    assert_eq!(
        state.take_web_intent(),
        Some(WebFileIntent::ClearRetainedHandle)
    );

    let err = state
        .open_png_bytes("broken.png", b"not-a-png")
        .unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(state.status_message, err);
    assert_eq!(state.canvas.width(), 5);
    assert_eq!(state.canvas.height(), 3);
}

#[test]
fn dropped_png_respects_clean_and_dirty_confirm_unsaved_flows() {
    let mut clean = small_state(4, 4);
    let dropped_png = sample_png(3, 2, Color::GREEN);
    clean.request_open_dropped_png("dropped_item".to_owned(), dropped_png.clone());
    assert_eq!(clean.canvas.width(), 3);
    assert_eq!(clean.canvas.height(), 2);
    assert_eq!(clean.active_path, Some(PathBuf::from("dropped_item.png")));

    // Dirty state prompts ConfirmUnsaved { action: OpenDropped }
    let mut dirty = dirty_state();
    dirty.active_path = Some(PathBuf::from("existing.png"));
    dirty.request_open_dropped_png("next.png".to_owned(), dropped_png.clone());
    assert_eq!(
        dirty.modal,
        ActiveModal::ConfirmUnsaved {
            action: PendingAction::OpenDropped
        }
    );

    // Cancelling preserves canvas and drops pending payload
    dirty.confirm_unsaved_cancel();
    assert_eq!(dirty.modal, ActiveModal::None);
    assert!(dirty.canvas.is_dirty());
    assert!(dirty.pending_dropped_file.is_none());

    // Discarding replaces canvas immediately
    dirty.request_open_dropped_png("next.png".to_owned(), dropped_png.clone());
    dirty.confirm_unsaved_discard();
    assert_eq!(dirty.canvas.width(), 3);
    assert_eq!(dirty.canvas.height(), 2);
    assert_eq!(dirty.active_path, Some(PathBuf::from("next.png")));
    assert!(!dirty.canvas.is_dirty());

    // Saving first executes OpenDropped after finish_external_save completes
    let mut save_first = dirty_state();
    save_first.active_path = Some(PathBuf::from("draft.png"));
    save_first.request_open_dropped_png("after_save.png".to_owned(), dropped_png);
    save_first.confirm_unsaved_save_web(true, true);
    assert!(matches!(
        save_first.take_web_intent(),
        Some(WebFileIntent::SaveInPlace { .. })
    ));
    assert_eq!(
        save_first.pending_after_save,
        Some(PendingAction::OpenDropped)
    );

    save_first.finish_external_save("draft.png", Ok(()));
    assert_eq!(save_first.pending_after_save, None);
    assert_eq!(save_first.canvas.width(), 3);
    assert_eq!(
        save_first.active_path,
        Some(PathBuf::from("after_save.png"))
    );
    assert_eq!(
        save_first.take_web_intent(),
        Some(WebFileIntent::ClearRetainedHandle)
    );
}

#[test]
fn web_save_and_save_as_cover_fs_access_and_download_fallback() {
    let mut state = dirty_state();

    // File System Access without retained handle -> SaveAsPicker
    let untitled_png = state.canvas.to_png_bytes().unwrap();
    state.queue_web_save(true, false);
    assert!(matches!(
        state.take_web_intent(),
        Some(WebFileIntent::SaveAsPicker {
            doc_gen,
            suggested_name,
            bytes,
            ..
        }) if doc_gen == state.document_generation
            && suggested_name == "untitled.png"
            && bytes == untitled_png
    ));

    // Completing Save updates active_path to basename and clears dirty
    state.finish_external_save("sprite", Ok(()));
    assert!(!state.canvas.is_dirty());
    assert_eq!(state.active_path, Some(PathBuf::from("sprite.png")));
    assert_eq!(state.status_message, "Saved sprite.png");

    // Subsequent FS Access Save with retained handle -> SaveInPlace
    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.end_stroke();
    state.queue_web_save(true, true);
    assert!(matches!(
        state.take_web_intent(),
        Some(WebFileIntent::SaveInPlace { .. })
    ));

    // FS Access Save As always prompts SaveAsPicker even when handle retained
    let expected_png = state.canvas.to_png_bytes().unwrap();
    state.queue_web_save_as(true);
    assert!(matches!(
        state.take_web_intent(),
        Some(WebFileIntent::SaveAsPicker {
            doc_gen,
            suggested_name,
            bytes,
            ..
        }) if doc_gen == state.document_generation
            && suggested_name == "sprite.png"
            && bytes == expected_png
    ));

    // Download fallback with active filename -> immediate Download intent
    state.queue_web_save(false, false);
    assert!(matches!(
        state.take_web_intent(),
        Some(WebFileIntent::Download {
            doc_gen,
            filename,
            bytes,
            ..
        }) if doc_gen == state.document_generation
            && filename == "sprite.png"
            && bytes == expected_png
    ));
}

#[test]
fn web_save_untitled_download_prompt_validates_filename_and_errors() {
    // Download fallback without active filename -> SaveAsPath filename prompt
    let mut untitled = dirty_state();
    untitled.queue_web_save(false, false);
    assert_eq!(
        untitled.modal,
        ActiveModal::SaveAsPath {
            path_text: "untitled.png".to_owned(),
            error: None,
        }
    );

    // Empty filename stays open with validation error
    if let ActiveModal::SaveAsPath { path_text, .. } = &mut untitled.modal {
        "   ".clone_into(path_text);
    }
    untitled.confirm_web_download_filename();
    assert!(matches!(
        untitled.modal,
        ActiveModal::SaveAsPath { error: Some(_), .. }
    ));

    // Valid filename closes modal and queues Download intent
    if let ActiveModal::SaveAsPath { path_text, .. } = &mut untitled.modal {
        "my_pixel_art".clone_into(path_text);
    }
    untitled.confirm_web_download_filename();
    assert_eq!(untitled.modal, ActiveModal::None);
    assert!(matches!(
        untitled.take_web_intent(),
        Some(WebFileIntent::Download { filename, .. }) if filename == "my_pixel_art.png"
    ));

    // Error and cancellation reset deferred state
    untitled.pending_after_save = Some(PendingAction::NewCanvas);
    untitled.open_save_as_modal();
    untitled.finish_external_save("", Err("Write permission denied".to_owned()));
    assert_eq!(untitled.status_message, "Write permission denied");
    assert_eq!(
        untitled.modal,
        ActiveModal::SaveAsPath {
            path_text: "untitled.png".to_owned(),
            error: Some("Write permission denied".to_owned()),
        }
    );

    untitled.pending_after_save = Some(PendingAction::OpenPath);
    untitled.cancel_external_file_op();
    assert_eq!(untitled.pending_after_save, None);
    assert_eq!(untitled.status_message, "Cancelled");
}

#[test]
fn confirm_unsaved_web_untitled_routes_through_download_modal_then_continues() {
    let mut state = dirty_state();
    state.queue_web_open();
    assert_eq!(state.take_web_intent(), Some(WebFileIntent::OpenPicker));

    // Save As fallback without FS access opens SaveAsPath
    state.queue_web_save_as(false);
    assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));
    state.close_modal();

    // ConfirmUnsaved on untitled canvas without FS access opens SaveAsPath with pending OpenPath
    state.request_open_path();
    state.confirm_unsaved_save_web(false, false);
    assert_eq!(state.pending_after_save, Some(PendingAction::OpenPath));
    assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));

    // Completing download opens modal cleanup, then finish_external_save runs pending action
    state.confirm_web_download_filename();
    assert!(matches!(
        state.take_web_intent(),
        Some(WebFileIntent::Download { .. })
    ));
    state.finish_external_save("untitled.png", Ok(()));
    assert_eq!(state.pending_after_save, None);
    assert!(!state.canvas.is_dirty());
}

#[test]
fn web_place_picker_and_place_png_bytes_preserve_canvas_and_handle_errors() {
    use crust_core::{Canvas, Color, Point};

    let mut state = super::super::PaintAppState::new();
    state.canvas = Canvas::new(10, 10, Color::WHITE).unwrap();
    assert!(state.canvas.set_pixel(0, 0, Color::RED));
    state.canvas.mark_clean();

    // Queueing web place emits PlacePicker with current doc_gen and seq without ConfirmUnsaved.
    let expected_gen = state.document_generation;
    state.queue_web_place();
    assert_eq!(
        state.take_web_intent(),
        Some(WebFileIntent::PlacePicker {
            doc_gen: expected_gen,
            seq: 1,
        })
    );
    assert_eq!(state.modal, ActiveModal::None);

    // Invalid PNG bytes surface error in status_message without mutating canvas or history.
    let err = state.place_png_bytes(b"not a png").unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(state.status_message, err);
    assert!(state.selection.is_none());
    assert!(!state.history.can_undo());
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));

    // Valid transparent + opaque 12x10 PNG auto-expands, composites alpha, and does not clear retained handle.
    let mut overlay = Canvas::new(12, 10, Color::TRANSPARENT).unwrap();
    assert!(overlay.set_pixel(1, 0, Color::BLUE));
    let png_bytes = overlay.to_png_bytes().unwrap();

    state.place_png_bytes(&png_bytes).unwrap();
    assert_eq!(state.take_web_intent(), None);
    assert_eq!(state.canvas.width(), 12);
    assert_eq!(state.canvas.height(), 10);
    let sel = state.selection.as_ref().unwrap();
    let floating = sel.floating.as_ref().unwrap();
    assert!(floating.composite_alpha);
    assert_eq!(floating.offset, Point::new(0, 0));

    // Preview preserves underlying RED pixel at (0,0) under transparent overlay pixel.
    let preview = state.display_rgba();
    assert_eq!(&preview[0..4], &[255, 0, 0, 255]);
    assert_eq!(&preview[4..8], &[0, 0, 255, 255]);

    // Escape cancels and restores 10x10 canvas without pushing history.
    state.cancel_selection_or_drag();
    assert_eq!(state.canvas.width(), 10);
    assert_eq!(state.canvas.height(), 10);
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert!(!state.history.can_undo());
}

#[test]
fn web_place_preserves_pending_save_continuation_and_rejects_stale_doc_gen() {
    use crust_core::{Canvas, Color};

    let mut state = dirty_state();
    state.request_new_canvas();
    state.confirm_unsaved_save_web(true, true);
    assert_eq!(state.pending_after_save, Some(PendingAction::NewCanvas));

    // Starting and canceling a web place does not discard pending_after_save.
    let gen_before = state.document_generation;
    state.queue_web_place();
    assert_eq!(
        state.take_web_intent(),
        Some(WebFileIntent::PlacePicker {
            doc_gen: gen_before,
            seq: 1,
        })
    );
    state.cancel_external_place_op(gen_before, 1);
    assert_eq!(state.pending_after_save, Some(PendingAction::NewCanvas));

    // Completing the in-flight save still opens NewCanvas.
    state.finish_external_save("saved.png", Ok(()));
    assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));
    state.close_modal();

    // Delivering a stale PlacePicker completion after New/Open is ignored.
    let overlay = Canvas::new(12, 10, Color::BLUE).unwrap();
    let png_bytes = overlay.to_png_bytes().unwrap();
    let replacement = Canvas::new(6, 6, Color::WHITE)
        .unwrap()
        .to_png_bytes()
        .unwrap();
    state
        .open_png_bytes("replacement.png", &replacement)
        .unwrap();
    assert_ne!(state.document_generation, gen_before);

    state.place_png_bytes_for_generation(gen_before, 1, &png_bytes);
    assert_eq!(state.canvas.width(), 6);
    assert_eq!(state.canvas.height(), 6);
    assert!(state.selection.is_none());

    state.fail_external_place_op(gen_before, 1, "stale error".to_owned());
    assert_ne!(state.status_message, "stale error");

    // Two same-document placements completing in reverse order: newer wins, older is ignored.
    let current_gen = state.document_generation;
    state.queue_web_place();
    let Some(WebFileIntent::PlacePicker { seq: seq1, .. }) = state.take_web_intent() else {
        panic!("expected PlacePicker seq1");
    };
    state.queue_web_place();
    let Some(WebFileIntent::PlacePicker { seq: seq2, .. }) = state.take_web_intent() else {
        panic!("expected PlacePicker seq2");
    };
    assert!(seq2 > seq1);

    let newer_png = Canvas::new(8, 8, Color::GREEN)
        .unwrap()
        .to_png_bytes()
        .unwrap();
    state.place_png_bytes_for_generation(current_gen, seq2, &newer_png);
    assert_eq!(state.canvas.width(), 8);
    assert_eq!(state.canvas.height(), 8);
    // Older seq1 arrives late and must be ignored without committing seq2 or replacing it.
    state.place_png_bytes_for_generation(current_gen, seq1, &png_bytes);
    assert_eq!(state.canvas.width(), 8);
    assert_eq!(state.canvas.height(), 8);
    assert!(!state.history.can_undo());
    // One Escape removes the newer floating image and restores the 6x6 canvas.
    state.cancel_selection_or_drag();
    assert_eq!(state.canvas.width(), 6);
    assert_eq!(state.canvas.height(), 6);
    assert!(!state.history.can_undo());
}

#[test]
fn web_save_picker_fallback_and_abort_cancel_semantics() {
    // 1. Explicit AbortError cancellation keeps dirty state and sets "Cancelled".
    let mut state = dirty_state();
    state.queue_web_save(true, false);
    assert!(matches!(
        state.take_web_intent(),
        Some(WebFileIntent::SaveAsPicker { .. })
    ));
    state.cancel_external_file_op();
    assert!(state.canvas.is_dirty());
    assert_eq!(state.status_message, "Cancelled");

    // 2. Non-AbortError fallback download completes via finish_external_save, clearing dirty
    //    and advancing any pending ConfirmUnsaved action.
    state.request_new_canvas();
    state.confirm_unsaved_save_web(true, true);
    assert_eq!(state.pending_after_save, Some(PendingAction::NewCanvas));
    assert!(matches!(
        state.take_web_intent(),
        Some(WebFileIntent::SaveInPlace { .. })
    ));
    state.finish_external_save("untitled", Ok(()));
    assert!(!state.canvas.is_dirty());
    assert_eq!(state.active_path, Some(PathBuf::from("untitled.png")));
    assert_eq!(state.status_message, "Saved untitled.png");
    assert_eq!(state.pending_after_save, None);
    assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));

    // 3. Blocked fallback download (e.g. SecurityError in sandboxed iframe without allow-downloads)
    //    must keep dirty state and not execute pending_after_save or open dropped PNG.
    state.close_modal();
    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.end_stroke();
    state.request_new_canvas();
    state.confirm_unsaved_save_web(true, false);
    let Some(WebFileIntent::SaveAsPicker {
        seq,
        doc_gen,
        snapshot_hash,
        ..
    }) = state.take_web_intent()
    else {
        panic!("expected SaveAsPicker");
    };
    state.finish_external_save_checked(
        seq,
        doc_gen,
        snapshot_hash,
        "",
        Err("SecurityError: Blocked download".to_owned()),
    );
    assert!(state.canvas.is_dirty());
    assert_eq!(state.pending_after_save, None);
    assert_eq!(state.status_message, "SecurityError: Blocked download");

    // 4. Later edit during in-flight SaveInPlace fallback keeps newer edits dirty.
    state.request_new_canvas();
    state.confirm_unsaved_save_web(true, true);
    let Some(WebFileIntent::SaveInPlace {
        seq,
        doc_gen,
        snapshot_hash,
        ..
    }) = state.take_web_intent()
    else {
        panic!("expected SaveInPlace");
    };
    state.set_primary_color(Color::BLUE);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.end_stroke();
    state.finish_external_save_checked(seq, doc_gen, snapshot_hash, ".png", Ok(()));
    assert!(state.canvas.is_dirty());
    assert_eq!(state.pending_after_save, None);
    assert_eq!(
        state.status_message,
        "Exported earlier snapshot as untitled.png (newer edits unsaved)"
    );
}

#[test]
fn web_save_commits_pending_text_before_snapshot_and_guards_dimension_rotation_and_seq() {
    use crust_core::{Canvas, Color, ImageTransform, Point, Tool};

    // 1. Saving with uncommitted text commits it before capturing snapshot_hash so completion
    //    marks the document clean.
    let mut state = small_state(20, 12);
    state.set_tool(Tool::Text);
    state.begin_text_entry(Point::new(2, 2), PointerButton::Primary);
    state.set_text_entry_text("HI");
    state.queue_web_save(true, true);
    let Some(WebFileIntent::SaveInPlace {
        seq,
        doc_gen,
        snapshot_hash,
        ..
    }) = state.take_web_intent()
    else {
        panic!("expected SaveInPlace");
    };
    assert!(state.text_entry.is_none());
    state.finish_external_save_checked(seq, doc_gen, snapshot_hash, "caption.png", Ok(()));
    assert!(!state.canvas.is_dirty());
    assert_eq!(state.active_path, Some(PathBuf::from("caption.png")));

    // 2. Dimension-only change (rotating a uniform 4x2 canvas to 2x4) invalidates snapshot_hash.
    let mut rect_state = super::super::PaintAppState::new();
    rect_state.canvas = Canvas::new(4, 2, Color::WHITE).unwrap();
    rect_state.canvas.mark_dirty();
    rect_state.queue_web_save(true, true);
    let Some(WebFileIntent::SaveInPlace {
        seq: rot_seq,
        doc_gen: rot_gen,
        snapshot_hash: rot_hash,
        ..
    }) = rect_state.take_web_intent()
    else {
        panic!("expected SaveInPlace");
    };
    rect_state.apply_transform(ImageTransform::Rotate90Cw);
    assert_eq!(
        (rect_state.canvas.width(), rect_state.canvas.height()),
        (2, 4)
    );
    rect_state.finish_external_save_checked(rot_seq, rot_gen, rot_hash, "rot.png", Ok(()));
    assert!(rect_state.canvas.is_dirty());

    // 3. Overlapping Save A and Save B (with dropped PNG attached to B): completing A first must
    //    NOT clear B's pending_after_save / pending_dropped_file, and completing B opens the drop.
    let dropped_png = Canvas::new(5, 5, Color::GREEN)
        .unwrap()
        .to_png_bytes()
        .unwrap();
    let mut overlap = dirty_state();
    overlap.queue_web_save(true, true);
    let Some(WebFileIntent::SaveInPlace {
        seq: seq_a,
        doc_gen: gen_a,
        snapshot_hash: hash_a,
        ..
    }) = overlap.take_web_intent()
    else {
        panic!("expected Save A");
    };

    overlap.set_primary_color(Color::RED);
    overlap.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    overlap.end_stroke();
    overlap.request_open_dropped_png("dropped.png".to_owned(), dropped_png);
    overlap.confirm_unsaved_save_web(true, true);
    let Some(WebFileIntent::SaveInPlace {
        seq: seq_b,
        doc_gen: gen_b,
        snapshot_hash: hash_b,
        ..
    }) = overlap.take_web_intent()
    else {
        panic!("expected Save B");
    };
    assert!(seq_b > seq_a);

    // Save A cancellation or completion arriving late -> ignored, B's continuation remains intact.
    overlap.cancel_external_save_op(seq_a);
    assert_eq!(overlap.pending_after_save, Some(PendingAction::OpenDropped));
    overlap.finish_external_save_checked(seq_a, gen_a, hash_a, "old.png", Ok(()));
    assert!(overlap.canvas.is_dirty());
    assert_eq!(overlap.pending_after_save, Some(PendingAction::OpenDropped));
    assert!(overlap.pending_dropped_file.is_some());

    // Save B completes -> opens dropped 5x5 PNG.
    overlap.finish_external_save_checked(seq_b, gen_b, hash_b, "new.png", Ok(()));
    assert_eq!((overlap.canvas.width(), overlap.canvas.height()), (5, 5));
    assert!(!overlap.canvas.is_dirty());
    assert_eq!(overlap.pending_after_save, None);
}

#[test]
fn web_io_inline_js_exercises_fallback_abort_security_and_blocked_contexts() {
    let src = include_str!("../../web_io.rs");
    let start = src
        .find("inline_js = r#\"")
        .map(|i| i + "inline_js = r#\"".len())
        .expect("inline_js start");
    let end = src[start..].find("\"#)]").expect("inline_js end") + start;
    let js_code = &src[start..end];

    // Verify key contracts in the production inline JS source.
    assert!(js_code.contains("function normalizePngFilename(filename)"));
    assert!(js_code.contains("base.toLowerCase() === \".png\""));
    assert!(js_code.contains("function isDownloadBlockedContext()"));
    assert!(!js_code.contains("pickerErr && pickerErr.name === \"SecurityError\""));

    // When Node.js is available (host environment), execute the production JS directly.
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        let harness = format!(
            r#"
{js_code}
let downloads = [];
let blocked = false;
globalThis.URL = {{ createObjectURL: () => "blob:1", revokeObjectURL: () => {{}} }};
globalThis.Blob = class {{ constructor(p) {{ this.p = p; }} }};
globalThis.HTMLAnchorElement = class {{}};
globalThis.HTMLAnchorElement.prototype.download = "";
globalThis.document = {{
  body: {{
    appendChild() {{}},
    removeChild() {{}},
  }},
  createElement: () => ({{
    style: {{}},
    click() {{ downloads.push(this.download); }},
    parentNode: globalThis.document.body,
  }}),
}};
globalThis.window = {{ frameElement: null }};

// 1. Absent picker -> <a download> fallback
let r1 = await pick_save_png("art", [1, 2, 3]);
if (r1.kind !== 0 || r1.name !== "art.png" || downloads[0] !== "art.png") throw new Error("absent picker failed");

// 2. SecurityError from picker in download-permitted context -> fallback succeeds
globalThis.window.showSaveFilePicker = async () => {{ const e = new Error("sec"); e.name = "SecurityError"; throw e; }};
let r2 = await pick_save_png("cross", [1, 2, 3]);
if (r2.kind !== 0 || r2.name !== "cross.png" || downloads[1] !== "cross.png") throw new Error("SecurityError fallback failed");

// 3. Picker returns handle "chosen.png", write throws NotAllowedError -> fallback uses "chosen.png"
globalThis.window.showSaveFilePicker = async () => ({{
  name: "chosen.png",
  async createWritable() {{ const e = new Error("denied"); e.name = "NotAllowedError"; throw e; }},
}});
let r3 = await pick_save_png("old.png", [1, 2, 3]);
if (r3.kind !== 0 || r3.name !== "chosen.png" || downloads[2] !== "chosen.png") throw new Error("chosen.png fallback failed");

// 4. AbortError -> cancelled without download
globalThis.window.showSaveFilePicker = async () => {{ const e = new Error("abort"); e.name = "AbortError"; throw e; }};
let r4 = await pick_save_png("cancel.png", [1, 2, 3]);
if (r4.kind !== 1 || downloads.length !== 3) throw new Error("AbortError failed");

// 5. Sandboxed iframe without allow-downloads -> blocked (kind 2), zero downloads
globalThis.window.frameElement = {{ getAttribute: () => "allow-scripts" }};
globalThis.window.showSaveFilePicker = undefined;
let r5 = await pick_save_png("blocked.png", [1, 2, 3]);
if (r5.kind !== 2 || downloads.length !== 3) throw new Error("blocked context failed");

// 6. Bare ".png" normalizes to "untitled.png"
globalThis.window.frameElement = null;
let r6 = await pick_save_png(".png", [1, 2, 3]);
if (r6.kind !== 0 || r6.name !== "untitled.png" || downloads[3] !== "untitled.png") throw new Error(".png norm failed");
"#
        );
        let out = std::process::Command::new("node")
            .args(["--input-type=module", "-e", &harness])
            .output()
            .expect("run node");
        assert!(
            out.status.success(),
            "node JS harness failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
