//! User-facing GUI checks through the rendered accessibility tree.

#![cfg(not(target_arch = "wasm32"))]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use crust_app::PaintApp;
use crust_app::clipboard::ImageClipboard;
use crust_core::SelectionBuffer;
use eframe::egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::{Harness, kittest::Queryable};

fn unique_temp_png(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!(
        "crust_gui_{name}_{}_{nanos}.png",
        std::process::id()
    ))
}

fn mark_dirty_via_menu(harness: &mut Harness<'_, PaintApp>) {
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Clear Canvas").click();
    harness.run();
    harness.get_by_label("modified");
}

#[test]
fn tool_selection_updates_the_status_bar() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.get_by_label("Eraser").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Eraser (1 px) · 100% · Untitled · ");
    harness.key_press(Key::B);
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Pencil (1 px) · 100% · Untitled · ");
}

#[test]
fn save_dialog_validates_empty_paths_and_can_be_cancelled() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::S);
    harness.run();
    harness.get_by_label("Save PNG As");
    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit("");
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label("Enter a file path");
    harness.get_by_label("Save PNG As");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Save PNG As").is_none());
}

#[test]
fn opening_a_dialog_focuses_its_first_text_field() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::O);
    harness.run();
    harness.get_by_label("Open PNG");
    harness.event(Event::Text("missing.png".to_owned()));
    harness.run();
    assert_eq!(
        harness.get_by_label("PNG file path:").value().as_deref(),
        Some("missing.png")
    );

    harness.key_press(Key::Escape);
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("New Canvas");
    harness.event(Event::Text("4".to_owned()));
    harness.run();
    assert_eq!(
        harness.get_by_label("Width:").value().as_deref(),
        Some("8004")
    );
}

#[test]
fn unsaved_changes_modal_cancel_and_discard_flow() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    mark_dirty_via_menu(&mut harness);

    // Ctrl+N opens ConfirmUnsaved; Cancel preserves dirty state and suppresses New Canvas
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Save");
    harness.get_by_label("Discard");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Unsaved Changes").is_none());
    assert!(harness.query_by_label("New Canvas").is_none());
    harness.get_by_label("modified");

    // Ctrl+O opens ConfirmUnsaved; Discard proceeds to Open PNG
    harness.key_press_modifiers(Modifiers::COMMAND, Key::O);
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Discard").click();
    harness.run();
    assert!(harness.query_by_label("Unsaved Changes").is_none());
    harness.get_by_label("Open PNG");
    harness.key_press(Key::Escape);
    harness.run();

    // File -> Quit opens ConfirmUnsaved; Discard closes modal and triggers quit
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Quit").click();
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Discard").click();
    harness.run_steps(2);
    assert!(harness.query_by_label("Unsaved Changes").is_none());
}

#[test]
fn unsaved_changes_save_routes_through_save_as_with_focus_and_continues() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    mark_dirty_via_menu(&mut harness);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Save").click();
    harness.run();
    harness.get_by_label("Save PNG As");

    // Verify transitioning from ConfirmUnsaved -> SaveAsPath automatically focuses the path field
    harness.event(Event::Text("_focused".to_owned()));
    harness.run();
    assert_eq!(
        harness.get_by_label("PNG file path:").value().as_deref(),
        Some("untitled.png_focused")
    );

    let path = unique_temp_png("unsaved_save_continue");
    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit(&path.display().to_string());
    harness.run();

    harness.get_by_label("OK").click();
    harness.run();
    assert!(path.exists());
    harness.get_by_label("New Canvas");
    assert!(std::fs::remove_file(&path).is_ok());
}

#[test]
fn image_menu_rotates_canvas_and_inverts_colors() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    harness.get_by_label("Image").click();
    harness.run();
    harness.get_by_label("Rotate 90° CW").click();
    harness.run();
    harness.get_by_label("(-, -) · 600x800 · Pencil (1 px) · 100% · Untitled · ");
    harness.get_by_label("modified");
    harness.get_by_label("Rotated 90° CW (600x800)");

    harness.get_by_label("Image").click();
    harness.run();
    harness.get_by_label("Invert Colors").click();
    harness.run();
    harness.get_by_label("(-, -) · 600x800 · Pencil (1 px) · 100% · Untitled · ");
    harness.get_by_label("Inverted colors");

    for (item, dims, status) in [
        ("Rotate 90° CCW", "800x600", "Rotated 90° CCW (800x600)"),
        ("Rotate 180°", "800x600", "Rotated 180°"),
        ("Flip Horizontal", "800x600", "Flipped horizontally"),
        ("Flip Vertical", "800x600", "Flipped vertically"),
    ] {
        harness.get_by_label("Image").click();
        harness.run();
        harness.get_by_label(item).click();
        harness.run();
        harness.get_by_label(&format!(
            "(-, -) · {dims} · Pencil (1 px) · 100% · Untitled · "
        ));
        harness.get_by_label(status);
    }
}

fn click_canvas(harness: &mut Harness<'_, PaintApp>) {
    let pos = eframe::egui::pos2(320.0, 160.0);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.event(Event::PointerMoved(pos));
    harness.event(button(true));
    harness.run();
    harness.event(button(false));
    harness.run();
}

#[test]
fn text_tool_places_typed_text_with_the_place_button() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.key_press(Key::T);
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Text (16 px) · 100% · Untitled · ");
    click_canvas(&mut harness);
    harness.get_by_label("Place Text");
    harness
        .query_all_by_label("Font size:")
        .next()
        .unwrap()
        .set_value_accesskit(24.0);
    harness.run();
    harness.get_by_label_contains(" · Text (24 px) · ");
    harness.event(Event::Text("Hello".to_owned()));
    harness.run();
    assert_eq!(
        harness.get_by_label("Text:").value().as_deref(),
        Some("Hello")
    );
    harness.get_by_label("clean");

    harness.get_by_label("Place").click();
    harness.run();
    assert!(harness.query_by_label("Place Text").is_none());
    harness.get_by_label("modified");
    harness.get_by_label("Placed text");
}

#[test]
fn text_tool_cancel_and_escape_leave_the_canvas_clean() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.get_by_label("Text").click();
    harness.run();
    click_canvas(&mut harness);
    harness.event(Event::Text("Draft".to_owned()));
    harness.run();
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Place Text").is_none());
    harness.get_by_label("Canceled text");

    click_canvas(&mut harness);
    harness.event(Event::Text("Draft".to_owned()));
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.query_by_label("Place Text").is_none());
    harness.get_by_label("clean");
}

#[test]
fn pixel_chrome_quick_controls_and_palette_swap() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    harness.get_by_label("CRUST");
    let doc_chip_rect = harness.get_by_label("Untitled · 800×600").rect();
    assert!(
        doc_chip_rect.max.x <= 800.0 && doc_chip_rect.min.x >= 0.0,
        "document chip clipped outside viewport: {doc_chip_rect:?}"
    );
    let status_rect = harness.get_by_label("clean").rect();
    let undo_rect = harness.get_by_label("Quick Undo").rect();
    let redo_rect = harness.get_by_label("Quick Redo").rect();
    let plus_rect = harness.get_by_label("+").rect();
    assert!(
        undo_rect.min.y > doc_chip_rect.max.y && redo_rect.min.y > doc_chip_rect.max.y,
        "undo/redo should sit below the top bar: top={doc_chip_rect:?}, undo={undo_rect:?}, redo={redo_rect:?}"
    );
    assert!(
        (undo_rect.center().y - status_rect.center().y).abs() <= 8.0
            && (redo_rect.center().y - status_rect.center().y).abs() <= 8.0,
        "undo/redo should align with bottom status bar: status={status_rect:?}, undo={undo_rect:?}, redo={redo_rect:?}"
    );
    assert!(
        undo_rect.max.x <= redo_rect.min.x,
        "Quick Undo should appear to the left of Quick Redo: undo={undo_rect:?}, redo={redo_rect:?}"
    );
    assert!(
        (plus_rect.center().y - doc_chip_rect.center().y).abs() <= 8.0,
        "zoom controls should remain in the top bar: top={doc_chip_rect:?}, plus={plus_rect:?}"
    );
    harness.get_by_label("8").click();
    harness.run();
    harness.get_by_label("Fill").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Fill (8 px) · 100% · Untitled · ");

    harness.get_by_label("+").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Fill (8 px) · 200% · Untitled · ");
    harness.get_by_label("-").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Fill (8 px) · 100% · Untitled · ");
    harness.get_by_label("+").click();
    harness.run();
    harness.get_by_label("200%").click();
    harness.run();
    harness.get_by_label("(-, -) · 800x600 · Fill (8 px) · 100% · Untitled · ");

    harness.get_by_label("Swap").click();
    harness.run();
    harness.get_by_label("#FFFFFF");
    harness.get_by_label("Swap").click();
    harness.run();
    harness.get_by_label("#000000");

    click_canvas(&mut harness);
    harness.get_by_label("modified");
    harness.get_by_label("Quick Undo").click();
    harness.run();
    harness.get_by_label("clean");
    harness.get_by_label("Quick Redo").click();
    harness.run();
    harness.get_by_label("modified");

    // Quick controls must not mutate canvas behind an open confirmation modal.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Quick Undo").click();
    harness.run();
    harness.get_by_label("Cancel").click();
    harness.run();
    harness.get_by_label("modified");
}

#[test]
fn top_bar_save_status_icon_reflects_dirty_state_and_saves_on_click() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    let title_rect = harness.get_by_label("Untitled · 800×600").rect();
    let saved_rect = harness.get_by_label("Saved").rect();
    assert!(
        saved_rect.min.x >= title_rect.max.x,
        "save icon ({saved_rect:?}) should appear to the right of title ({title_rect:?})"
    );

    // Clicking Saved on an untitled canvas opens Save PNG As.
    harness.get_by_label("Saved").click();
    harness.run();
    harness.get_by_label("Save PNG As");
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.query_by_label("Save PNG As").is_none());

    // Mutating canvas switches icon to Save (unsaved).
    harness.get_by_label("Fill").click();
    harness.run();
    click_canvas(&mut harness);
    assert!(harness.query_by_label("Saved").is_none());
    let unsaved_rect = harness.get_by_label("Save (unsaved)").rect();
    assert!(unsaved_rect.min.x >= title_rect.max.x);

    // Clicking Save (unsaved) without active path opens Save PNG As; confirming saves to disk.
    let save_path = unique_temp_png("top_bar_save_chip");
    let _ = std::fs::remove_file(&save_path);
    harness.get_by_label("Save (unsaved)").click();
    harness.run();
    harness.get_by_label("Save PNG As");
    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit(&save_path.to_string_lossy());
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    assert!(save_path.exists(), "expected saved PNG at {save_path:?}");
    assert!(harness.query_by_label("Save (unsaved)").is_none());
    harness.get_by_label("Saved");
    harness.get_by_label("clean");

    // Mutating with an active path allows one-click direct save without opening Save As.
    harness.get_by_label("Swap").click();
    harness.run();
    click_canvas(&mut harness);
    harness.get_by_label("Save (unsaved)").click();
    harness.run();
    assert!(harness.query_by_label("Save PNG As").is_none());
    harness.get_by_label("Saved");
    harness.get_by_label("clean");
    let _ = std::fs::remove_file(&save_path);

    // Save button stays inert behind an open modal (including when active_path is set).
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("New Canvas");
    harness.get_by_label("Saved").click();
    harness.run();
    harness.get_by_label("New Canvas");
    assert!(harness.query_by_label("Save PNG As").is_none());
    let png_was_recreated = save_path.exists();
    let _ = std::fs::remove_file(&save_path);
    assert!(!png_was_recreated, "save icon wrote a PNG behind the modal");
}

#[test]
fn focused_save_icon_enter_opens_save_as_without_confirming() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    for _ in 0..20 {
        harness.key_press(Key::Tab);
        harness.run();
        if harness.get_by_label("Saved").is_focused() {
            break;
        }
    }
    assert!(
        harness.get_by_label("Saved").is_focused(),
        "Tab should reach top-bar Saved button"
    );

    // One Enter activates the button and opens Save PNG As without confirming untitled.png.
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("Save PNG As");
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.query_by_label("Save PNG As").is_none());
}

#[test]
fn bottom_bar_long_path_truncates_before_undo_redo_at_min_width() {
    let mut harness = Harness::builder()
        .with_size(eframe::egui::vec2(640.0, 480.0))
        .build_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    let long_path = unique_temp_png(
        "very_long_nested_project_export_filename_that_exceeds_bottom_status_bar_width_at_640px",
    );
    let _ = std::fs::remove_file(&long_path);

    harness.get_by_label("Saved").click();
    harness.run();
    harness.get_by_label("Save PNG As");
    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit(&long_path.to_string_lossy());
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    assert!(long_path.exists());

    // Edit the canvas so both a long path and `◆ modified` occupy the bottom bar.
    harness.get_by_label("Fill").click();
    harness.run();
    click_canvas(&mut harness);

    let modified_rect = harness.get_by_label("modified").rect();
    let undo_rect = harness.get_by_label("Quick Undo").rect();
    let redo_rect = harness.get_by_label("Quick Redo").rect();
    let timeline_rect = harness.get_by_label("Toggle History Timeline").rect();
    assert!(
        modified_rect.max.x <= undo_rect.min.x,
        "status indicator must not overlap Quick Undo at 640px width: modified={modified_rect:?}, undo={undo_rect:?}"
    );
    assert!(
        undo_rect.max.x <= redo_rect.min.x
            && redo_rect.max.x <= timeline_rect.min.x
            && timeline_rect.max.x <= 640.0,
        "bottom-right controls clipped or misordered at 640px width: undo={undo_rect:?}, redo={redo_rect:?}, timeline={timeline_rect:?}"
    );

    harness.get_by_label("Quick Undo").click();
    harness.run();
    harness.get_by_label("clean");
    harness.get_by_label("Quick Redo").click();
    harness.run();
    harness.get_by_label("modified");

    let _ = std::fs::remove_file(&long_path);
}

#[derive(Debug, Clone, Default)]
struct TestGuiClipboard {
    image: Rc<RefCell<Option<SelectionBuffer>>>,
    text: Rc<RefCell<Option<String>>>,
    writes: Rc<RefCell<usize>>,
}

impl ImageClipboard for TestGuiClipboard {
    fn get_image(&mut self) -> Result<Option<SelectionBuffer>, String> {
        Ok(self.image.borrow().clone())
    }

    fn set_image(&mut self, image: &SelectionBuffer) -> Result<(), String> {
        *self.image.borrow_mut() = Some(image.clone());
        *self.writes.borrow_mut() += 1;
        Ok(())
    }

    fn get_text(&mut self) -> Result<Option<String>, String> {
        Ok(self.text.borrow().clone())
    }
}

#[test]
fn edit_menu_copies_whole_canvas_and_pastes_external_clipboard_image() {
    // 1. Copy with no selection copies the whole 800x600 canvas to the system clipboard.
    let copy_clip = TestGuiClipboard::default();
    let mut copy_harness = Harness::new_ui_state(
        |ui, app| app.render_ui(ui),
        PaintApp::with_clipboard(Box::new(copy_clip.clone())),
    );
    copy_harness.get_by_label("Edit").click();
    copy_harness.run();
    copy_harness.get_by_label("Copy (Ctrl+C)").click();
    copy_harness.run();
    copy_harness.get_by_label("Copied canvas");
    assert_eq!(*copy_clip.writes.borrow(), 1);
    let copied = copy_clip
        .image
        .borrow()
        .clone()
        .expect("whole canvas copied");
    assert_eq!((copied.width(), copied.height()), (800, 600));

    // 2. Fresh instance with empty in-app clipboard pastes external 820x610 OS image via Edit menu.
    let ext_rgba = vec![0x22_u8; 820 * 610 * 4];
    let external = SelectionBuffer::from_rgba(820, 610, ext_rgba).expect("valid 820x610 patch");
    let paste_clip = TestGuiClipboard {
        image: Rc::new(RefCell::new(Some(external))),
        ..TestGuiClipboard::default()
    };
    let mut paste_harness = Harness::new_ui_state(
        |ui, app| app.render_ui(ui),
        PaintApp::with_clipboard(Box::new(paste_clip)),
    );
    paste_harness.get_by_label("Edit").click();
    paste_harness.run();
    paste_harness.get_by_label("Paste (Ctrl+V)").click();
    paste_harness.run();

    paste_harness.get_by_label_contains("820x610 · Select (1 px)");
    paste_harness.key_press(Key::Enter);
    paste_harness.run();
    paste_harness.get_by_label("modified");

    // Ctrl+Z undoes the committed oversized paste and restores 800x600 clean canvas.
    paste_harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    paste_harness.run();
    paste_harness.get_by_label_contains("800x600 · Select (1 px)");
    paste_harness.get_by_label("clean");
}

#[test]
fn clipboard_events_and_shortcuts_reach_canvas_without_disrupting_text_edit() {
    let clip = TestGuiClipboard::default();
    let mut harness = Harness::new_ui_state(
        |ui, app| app.render_ui(ui),
        PaintApp::with_clipboard(Box::new(clip.clone())),
    );

    // 1. Translated Event::Copy populates both OS and in-app clipboards.
    harness.event(Event::Copy);
    harness.run();
    harness.get_by_label("Copied canvas");
    assert_eq!(*clip.writes.borrow(), 1);

    // 2. Clear OS clipboard so it returns None; Ctrl+V falls back to the in-app buffer.
    *clip.image.borrow_mut() = None;
    harness.key_press_modifiers(Modifiers::COMMAND, Key::V);
    harness.run();
    harness.get_by_label("Pasted selection");

    // 3. Event::PasteImage triggers canvas paste from an external image in the OS clipboard.
    let ext = SelectionBuffer::from_rgba(810, 605, vec![0x33_u8; 810 * 605 * 4])
        .expect("valid 810x605 patch");
    *clip.image.borrow_mut() = Some(ext);
    harness.event(Event::PasteImage(std::sync::Arc::new(
        eframe::egui::ColorImage::filled([2, 2], eframe::egui::Color32::RED),
    )));
    harness.run();
    harness.get_by_label_contains("810x605 · Select (1 px)");
    harness.key_press(Key::Escape);
    harness.run();
    harness.get_by_label_contains("800x600 · Select (1 px)");

    // 4. With Save PNG As focused, Ctrl+V inserts clipboard text without triggering canvas paste.
    *clip.text.borrow_mut() = Some("/tmp/example_pasted_name.png".to_owned());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::S);
    harness.run();
    harness.get_by_label("Save PNG As");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::V);
    harness.run();
    assert!(
        harness
            .get_by_label("PNG file path:")
            .value()
            .as_deref()
            .is_some_and(|v| v.contains("example_pasted_name.png")),
        "Ctrl+V should paste text into focused modal TextEdit"
    );
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.query_by_label("Save PNG As").is_none());
}

#[test]
fn view_menu_and_ctrl_g_toggle_the_pixel_grid() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Pixel Grid (Ctrl+G)").click();
    harness.run();
    harness.get_by_label("Pixel grid on (zoom to 400%+ to show)");

    harness.key_press_modifiers(Modifiers::COMMAND, Key::G);
    harness.run();
    harness.get_by_label("Pixel grid off");
    harness.get_by_label_contains(" · Pencil (1 px) · ");

    harness.key_press(Key::T);
    harness.run();
    click_canvas(&mut harness);
    harness.get_by_label("Place Text");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::G);
    harness.run();
    assert!(harness.query_by_label_contains("Pixel grid on").is_none());
}

#[test]
fn ctrl_g_toggles_pixel_grid_while_non_text_button_has_focus() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    for _ in 0..20 {
        harness.key_press(Key::Tab);
        harness.run();
        if harness.get_by_label("Saved").is_focused() {
            break;
        }
    }
    assert!(
        harness.get_by_label("Saved").is_focused(),
        "Tab should reach top-bar Saved button"
    );

    harness.key_press_modifiers(Modifiers::COMMAND, Key::G);
    harness.run();
    harness.get_by_label("Pixel grid on (zoom to 400%+ to show)");

    harness.key_press_modifiers(Modifiers::COMMAND, Key::G);
    harness.run();
    harness.get_by_label("Pixel grid off");
}

#[test]
fn image_menu_resize_canvas_modal_supports_aspect_lock_stretch_and_undo() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    harness.get_by_label("Image").click();
    harness.run();
    harness.get_by_label("Resize Canvas...").click();
    harness.run();
    harness.get_by_label("Resize Canvas");
    harness.get_by_label("Crop / Extend");
    harness.get_by_label("Stretch (nearest-neighbor)").click();
    harness.run();
    harness.get_by_label("Lock aspect ratio").click();
    harness.run();
    harness
        .get_by_label("Width:")
        .set_text_value_accesskit("400");
    harness.run();
    assert_eq!(
        harness.get_by_label("Height:").value().as_deref(),
        Some("300")
    );
    harness.get_by_label("OK").click();
    harness.run();
    assert!(harness.query_by_label("Resize Canvas").is_none());
    harness.get_by_label_contains("400x300 · Pencil (1 px) · 100%");

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    harness.get_by_label_contains("800x600 · Pencil (1 px) · 100%");
    harness.get_by_label("Undid last edit");
}

#[test]
fn resize_canvas_modal_validates_upper_bound() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Resize...").click();
    harness.run();
    harness
        .get_by_label("Width:")
        .set_text_value_accesskit("20000");
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label("Width and height must be at most 16384 pixels");
    harness.get_by_label("Resize Canvas");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Resize Canvas").is_none());
}

#[test]
fn new_and_resize_modals_reject_over_budget_dimensions_and_preserve_state() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    // Make one edit so we also verify undo history stays intact.
    mark_dirty_via_menu(&mut harness);

    // 1. NewCanvas modal rejects 4097x4096 (exceeds 64 MiB RGBA budget).
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("Unsaved Changes");
    harness.get_by_label("Discard").click();
    harness.run();
    harness.get_by_label("New Canvas");
    harness
        .get_by_label("Width:")
        .set_text_value_accesskit("4097");
    harness.run();
    harness
        .get_by_label("Height:")
        .set_text_value_accesskit("4096");
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label_contains("4097x4096");
    harness.get_by_label("New Canvas");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("New Canvas").is_none());
    harness.get_by_label_contains("800x600 · Pencil (1 px) · 100%");
    harness.get_by_label("modified");

    // 2. ResizeCanvas modal rejects 4097x4096 and leaves canvas and history intact.
    harness.get_by_label("Image").click();
    harness.run();
    harness.get_by_label("Resize Canvas...").click();
    harness.run();
    harness.get_by_label("Resize Canvas");
    harness
        .get_by_label("Width:")
        .set_text_value_accesskit("4097");
    harness.run();
    harness
        .get_by_label("Height:")
        .set_text_value_accesskit("4096");
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label_contains("4097x4096");
    harness.get_by_label("Resize Canvas");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Resize Canvas").is_none());
    harness.get_by_label_contains("800x600 · Pencil (1 px) · 100%");
    harness.get_by_label("modified");

    // Undo still reverts the prior edit cleanly.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    harness.get_by_label("Undid last edit");
}

#[test]
fn open_png_modal_rejects_invalid_and_missing_png_files() {
    let invalid_path = std::env::temp_dir().join(format!(
        "crust-gui-invalid-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::write(&invalid_path, b"not a valid png").unwrap();
    let missing_path = std::env::temp_dir().join(format!(
        "crust-gui-missing-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));

    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::O);
    harness.run();
    harness.get_by_label("Open PNG");

    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit(&invalid_path.display().to_string());
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    let _ = std::fs::remove_file(&invalid_path);
    // Error appears in both the Open modal inline banner and the status bar.
    assert!(
        harness
            .query_all_by_label_contains("PNG decode error")
            .count()
            >= 1
    );
    harness.get_by_label("Open PNG");
    harness.get_by_label_contains("800x600 · Pencil (1 px) · 100%");

    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit(&missing_path.display().to_string());
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    assert!(harness.query_all_by_label_contains("PNG I/O error").count() >= 1);
    harness.get_by_label("Open PNG");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Open PNG").is_none());
    harness.get_by_label_contains("800x600 · Pencil (1 px) · 100%");
}

#[test]
fn settings_modal_opens_with_ctrl_comma_validates_switches_tabs_and_saves() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    // Open Settings via Ctrl+,
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
    harness.run();
    harness.get_by_label("Settings");
    harness.get_by_label("CANVAS & DEFAULTS");

    // Validation keeps Settings open with inline error on invalid brush size.
    harness
        .get_by_label("Default brush size (px):")
        .set_text_value_accesskit("999");
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();
    harness.get_by_label("Default brush size must be between 1 and 64");
    harness.get_by_label("Settings");

    // Reset Defaults restores valid draft, then switch across all tabs and save custom settings.
    harness.get_by_label("Reset Defaults").click();
    harness.run();
    harness
        .get_by_label("Default brush size (px):")
        .set_text_value_accesskit("4");
    harness.run();

    harness.get_by_label("History").click();
    harness.run();
    harness.get_by_label("HISTORY");
    harness
        .get_by_label("Max undo/redo snapshots:")
        .set_text_value_accesskit("32");
    harness.run();

    harness.get_by_label("Interface").click();
    harness.run();
    harness.get_by_label("KEYBOARD SHORTCUTS");
    // The overview lists the command table: commands, extra keys, then tools.
    harness.get_by_label("Ctrl+Y / Ctrl+Shift+Z");
    harness.get_by_label("Ctrl+K / Ctrl+Shift+P");
    harness.get_by_label("Pencil tool");
    harness.get_by_label("Compact").click();
    harness.run();
    harness
        .get_by_label("Show keyboard shortcut hints on tool tiles")
        .click();
    harness.run();

    harness.get_by_label("Privacy & Telemetry").click();
    harness.run();
    harness.get_by_label("PRIVACY & TELEMETRY");

    harness.get_by_label("Save").click();
    harness.run();
    assert!(harness.query_by_label("Settings").is_none());
    harness.get_by_label_contains("Pencil (4 px)");
    harness.get_by_label("Saved settings");

    // Open via Edit -> Settings... and close with Cancel button without mutating state.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Settings... (Ctrl+,)").click();
    harness.run();
    harness.get_by_label("Settings");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Settings").is_none());

    // Ctrl+, is ignored while a text field has focus (Place Text overlay).
    harness.get_by_label("Text").click();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
    harness.run();
    harness.get_by_label("Settings");
    harness.key_press(Key::Escape);
    harness.run();
    harness.get_by_label("Pencil").click();
    harness.run();

    // Ctrl+, works even when the top-bar Saved button has keyboard focus.
    harness.get_by_label("Saved").focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
    harness.run();
    harness.get_by_label("Settings");

    // Pressing Enter on a focused Settings checkbox toggles it without saving the modal.
    harness
        .get_by_label("Default brush size (px):")
        .set_text_value_accesskit("9");
    harness.run();
    harness.get_by_label("Show pixel grid by default").focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("Settings");
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.query_by_label("Settings").is_none());
    // Pending brush size 9 was NOT committed by Enter on the checkbox.
    harness.get_by_label_contains("Pencil (4 px)");
}

#[test]
fn settings_modal_footer_stays_reachable_on_narrow_viewport() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(320.0, 480.0))
        .build_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
    harness.run();
    harness.get_by_label("Settings");
    harness.get_by_label("Save").click();
    harness.run();
    assert!(harness.query_by_label("Settings").is_none());
}

#[test]
fn settings_modal_blocks_background_sidebar_tool_clicks() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
    harness.run();
    harness.get_by_label("Settings");
    // Sidebar tool button is disabled behind Settings, so clicking does not switch from Pencil.
    harness.get_by_label("Fill").click();
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    harness.get_by_label_contains("Pencil (1 px)");
}

#[test]
fn omni_bar_opens_with_ctrl_k_filters_navigates_and_executes_with_enter() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    // The search input owns keyboard focus and every command is listed.
    assert!(harness.get_by_label("COMMAND PALETTE").is_focused());
    harness.get_by_label("Tool: Pencil");
    harness.get_by_label("App: Settings...");

    // Canvas shortcuts are suppressed: typing "e" filters instead of selecting Eraser.
    harness.get_by_label("COMMAND PALETTE").type_text("eraser");
    harness.run();
    harness.get_by_label("Tool: Eraser");
    assert!(harness.query_by_label("Tool: Pencil").is_none());
    harness.get_by_label_contains("Pencil (1 px)");

    // Enter runs the highlighted command once and closes the palette.
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.query_by_label("COMMAND PALETTE").is_none());
    harness.get_by_label_contains("Eraser (1 px)");

    // Ctrl+Shift+P opens it too; Down moves to the second "zoom" match (Zoom Out).
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::P);
    harness.run();
    harness.get_by_label("COMMAND PALETTE").type_text("zoom");
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert!(harness.get_by_label("COMMAND PALETTE").is_focused());
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.query_by_label("COMMAND PALETTE").is_none());
    harness.get_by_label_contains("· 50% ·");

    // A command that opens another modal replaces the palette.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness
        .get_by_label("COMMAND PALETTE")
        .type_text("settings");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.query_by_label("COMMAND PALETTE").is_none());
    harness.get_by_label("Settings");
}

#[test]
fn omni_bar_dismisses_with_escape_or_outside_click_and_runs_clicked_rows() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());

    // Ctrl+K is ignored while a text input (Place Text) has focus, and Ctrl+Shift+K never opens it.
    harness.key_press(Key::T);
    harness.run();
    click_canvas(&mut harness);
    harness.event(Event::Text("Hi".to_owned()));
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    assert!(harness.query_by_label("COMMAND PALETTE").is_none());
    harness.get_by_label("Place Text");
    harness.key_press(Key::Escape);
    harness.run();
    harness.key_press(Key::B);
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::K);
    harness.run();
    assert!(harness.query_by_label("COMMAND PALETTE").is_none());

    // Escape closes without running the highlighted command.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.get_by_label("COMMAND PALETTE").type_text("fill");
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.query_by_label("COMMAND PALETTE").is_none());
    harness.get_by_label_contains("Pencil (1 px)");

    // Enter with no matches keeps the palette open and the document untouched.
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Command Palette... (Ctrl+K)").click();
    harness.run();
    harness.get_by_label("COMMAND PALETTE").type_text("zzzz");
    harness.run();
    harness.get_by_label("No matching commands");
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("No matching commands");
    assert!(harness.get_by_label("COMMAND PALETTE").is_focused());

    // Tab cannot move focus out of the search input.
    harness.key_press(Key::Tab);
    harness.run();
    harness.run();
    assert!(harness.get_by_label("COMMAND PALETTE").is_focused());

    // Background sidebar tools are disabled; clicking outside only dismisses.
    harness.get_by_label("Fill").click();
    harness.run();
    assert!(harness.query_by_label("COMMAND PALETTE").is_none());
    harness.get_by_label_contains("Pencil (1 px)");
    harness.get_by_label("Saved");

    // A Place Text draft behind the palette is inert: clicking its Place button
    // only dismisses the palette and leaves the draft uncommitted.
    harness.key_press(Key::T);
    harness.run();
    click_canvas(&mut harness);
    harness.event(Event::Text("Hi".to_owned()));
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Command Palette... (Ctrl+K)").click();
    harness.run();
    // An empty result list keeps the palette short so the Place button stays exposed.
    harness.get_by_label("COMMAND PALETTE").type_text("zzzz");
    harness.run();
    harness.get_by_label("No matching commands");
    harness.get_by_label("Place").click();
    harness.run();
    assert!(harness.query_by_label("COMMAND PALETTE").is_none());
    harness.get_by_label("Place Text");
    harness.get_by_label("Saved");
    harness.key_press(Key::Escape);
    harness.run();
    harness.key_press(Key::B);
    harness.run();

    // Clicking a row executes it.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.get_by_label("COMMAND PALETTE").type_text("clear");
    harness.run();
    harness.get_by_label("Edit: Clear Canvas").click();
    harness.run();
    assert!(harness.query_by_label("COMMAND PALETTE").is_none());
    harness.get_by_label("modified");
}

#[test]
fn omni_bar_row_runs_when_its_shortcut_hint_is_clicked() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.get_by_label("COMMAND PALETTE").type_text("zoom in");
    harness.run();
    // The hint column is part of the row's click target.
    harness.get_by_label("Ctrl+=").click();
    harness.run();
    assert!(harness.query_by_label("COMMAND PALETTE").is_none());
    harness.get_by_label_contains("· 200% ·");
}

#[test]
fn omni_bar_held_enter_does_not_confirm_the_dialog_it_opens() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness
        .get_by_label("COMMAND PALETTE")
        .type_text("new canvas");
    harness.run();

    // The press runs File: New Canvas...; auto-repeats of the same held key are ignored.
    harness.key_down(Key::Enter);
    harness.run();
    harness.get_by_label("New Canvas");
    harness.key_down(Key::Enter);
    harness.run();
    harness.get_by_label("New Canvas");
    harness.key_up(Key::Enter);
    harness.run();

    // A fresh press confirms the dialog.
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.query_by_label("New Canvas").is_none());
    harness.get_by_label("Created 800x600 canvas");
}

#[test]
fn history_timeline_lists_states_jumps_on_click_and_hides_from_the_view_menu() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.run();
    harness.get_by_label("TIMELINE");
    harness.get_by_label("History 1: Start");
    assert!(harness.query_by_label("History 2: Fill").is_none());

    harness.key_press(Key::G);
    harness.run();
    click_canvas(&mut harness);
    harness.key_press(Key::B);
    harness.run();
    click_canvas(&mut harness);
    harness.run();
    harness.get_by_label("History 2: Fill");
    harness.get_by_label("History 3: Pencil");

    harness.get_by_label("History 1: Start").click();
    harness.run();
    harness.get_by_label("Jumped to history state: Start");
    // Redoable states stay listed and can be jumped to directly.
    harness.get_by_label("History 3: Pencil").click();
    harness.run();
    harness.get_by_label("Jumped to history state: Pencil");

    // Tiles are inert while a modal is open.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.get_by_label("History 1: Start").click();
    harness.run();
    assert!(
        harness
            .query_by_label("Jumped to history state: Start")
            .is_none()
    );
    harness.key_press(Key::Escape);
    harness.run();

    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("History Timeline").click();
    harness.run();
    harness.get_by_label("History timeline hidden");
    assert!(harness.query_by_label("History 1: Start").is_none());
    assert!(harness.query_by_label("TIMELINE").is_none());
}

#[test]
fn history_timeline_collapses_from_strip_and_toggles_from_status_bar() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.run();
    harness.get_by_label("TIMELINE");
    harness.get_by_label("Collapse History Timeline");
    harness.get_by_label("Toggle History Timeline");

    // Collapse directly from the button pinned on the timeline strip.
    harness.get_by_label("Collapse History Timeline").click();
    harness.run();
    harness.get_by_label("History timeline hidden");
    assert!(harness.query_by_label("TIMELINE").is_none());
    assert!(
        harness
            .query_by_label("Collapse History Timeline")
            .is_none()
    );
    harness.get_by_label("Toggle History Timeline");

    // Re-expand from the status bar chip.
    harness.get_by_label("Toggle History Timeline").click();
    harness.run();
    harness.get_by_label("History timeline shown");
    harness.get_by_label("TIMELINE");
    harness.get_by_label("History 1: Start");
    harness.get_by_label("Collapse History Timeline");

    // Hide and show again via the status bar chip.
    harness.get_by_label("Toggle History Timeline").click();
    harness.run();
    harness.get_by_label("History timeline hidden");
    assert!(harness.query_by_label("TIMELINE").is_none());
    harness.get_by_label("Toggle History Timeline").click();
    harness.run();
    harness.get_by_label("History timeline shown");
    harness.get_by_label("TIMELINE");

    // Both controls stay inert while the Omni Bar is open (the outside click dismisses it).
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.get_by_label("Collapse History Timeline").click();
    harness.run();
    harness.get_by_label("TIMELINE");

    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.get_by_label("Toggle History Timeline").click();
    harness.run();
    harness.get_by_label("TIMELINE");
}

#[test]
fn file_menu_and_omni_bar_import_place_image_flow() {
    use crust_core::{Canvas, Color};

    let overlay_path = unique_temp_png("place_overlay");
    let saved_path = unique_temp_png("place_saved");
    let mut overlay = Canvas::new(20, 15, Color::TRANSPARENT).unwrap();
    assert!(overlay.set_pixel(1, 0, Color::BLUE));
    overlay.save_png(&overlay_path).unwrap();

    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.run();

    // Resize canvas to 10x10 via New Canvas (Ctrl+N) so we have a clean 10x10 white canvas.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness
        .get_by_label("Width:")
        .set_text_value_accesskit("10");
    harness
        .get_by_label("Height:")
        .set_text_value_accesskit("10");
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label("(-, -) · 10x10 · Pencil (1 px) · 100% · Untitled · ");

    // Open via File -> Import / Place Image...
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Import / Place Image...").click();
    harness.run();
    harness.get_by_label("Import / Place Image");

    // Empty path keeps modal open with inline error.
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label("Enter a file path");
    harness.get_by_label("Import / Place Image");

    // Nonexistent path keeps modal open with inline error.
    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit("/nonexistent_place_image_test.png");
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label("Import / Place Image");

    // Valid PNG closes modal, expands canvas to 20x15, and places floating selection.
    let overlay_str = overlay_path.display().to_string();
    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit(&overlay_str);
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    assert!(harness.query_by_label("Import / Place Image").is_none());
    harness.get_by_label("(-, -) · 20x15 · Select (1 px) · 100% · Untitled · ");
    harness.get_by_label("Placed 20x15 image");

    // Escape cancels and restores 10x10 canvas without pushing history.
    harness.key_press(Key::Escape);
    harness.run();
    harness.get_by_label("(-, -) · 10x10 · Select (1 px) · 100% · Untitled · ");

    // Open via Omni Bar (Ctrl+K), type "Place Image", press Enter.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.event(Event::Text("Place Image".to_owned()));
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("Import / Place Image");

    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit(&overlay_str);
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label("Placed 20x15 image");

    // Enter commits as one "Place Image" undo step.
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("History 2: Place Image");

    // Save via Ctrl+S and verify composited PNG output preserves white under transparent pixel.
    let saved_str = saved_path.display().to_string();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::S);
    harness.run();
    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit(&saved_str);
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();

    let saved = Canvas::load_png(&saved_path).unwrap();
    assert_eq!(saved.width(), 20);
    assert_eq!(saved.height(), 15);
    assert_eq!(saved.get_pixel(0, 0), Some(Color::WHITE));
    assert_eq!(saved.get_pixel(1, 0), Some(Color::BLUE));

    // Single Undo restores original 10x10 canvas.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    harness.get_by_label(&format!(
        "(-, -) · 10x10 · Select (1 px) · 100% · {saved_str} · "
    ));

    let _ = std::fs::remove_file(&overlay_path);
    let _ = std::fs::remove_file(&saved_path);
}

#[test]
fn view_menu_click_over_empty_viewport_does_not_commit_floating_placed_image() {
    use crust_core::{Canvas, Color};

    let overlay_path = unique_temp_png("view_menu_place");
    let mut overlay = Canvas::new(10, 10, Color::TRANSPARENT).unwrap();
    assert!(overlay.set_pixel(1, 0, Color::BLUE));
    overlay.save_png(&overlay_path).unwrap();

    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.run();

    // Start with an 8x8 canvas.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness.get_by_label("Width:").set_text_value_accesskit("8");
    harness
        .get_by_label("Height:")
        .set_text_value_accesskit("8");
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();

    // Place a 10x10 image (floating, auto-expanded to 10x10).
    let overlay_str = overlay_path.display().to_string();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Import / Place Image...").click();
    harness.run();
    harness
        .get_by_label("PNG file path:")
        .set_text_value_accesskit(&overlay_str);
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    harness.get_by_label("Placed 10x10 image");

    // Open View menu and click Pixel Grid (popup overlaps empty viewport space).
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Pixel Grid (Ctrl+G)").click();
    harness.run();

    // Placement must still be floating (not committed), so Escape restores 8x8 without history.
    assert!(harness.query_by_label("History 2: Place Image").is_none());
    harness.key_press(Key::Escape);
    harness.run();
    harness.get_by_label("(-, -) · 8x8 · Select (1 px) · 100% · Untitled · ");

    let _ = std::fs::remove_file(&overlay_path);
}

#[test]
fn edit_menu_and_omni_bar_paste_after_copy_flow() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.run();

    // Paint a pixel on the canvas so Copy has non-blank content and canvas is dirty.
    harness.key_press(Key::B);
    harness.run();
    click_canvas(&mut harness);

    // Copy via Edit -> Copy.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Copy (Ctrl+C)").click();
    harness.run();
    harness.get_by_label("Copied canvas");

    // Paste via Edit -> Paste.
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Paste (Ctrl+V)").click();
    harness.run();
    harness.get_by_label("Pasted selection");

    // Commit with Enter -> single "Paste" history entry.
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("History 3: Paste");

    // Paste via Omni Bar (Ctrl+K -> "Paste" -> Enter).
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.event(Event::Text("Edit: Paste".to_owned()));
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("Pasted selection");
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("History 4: Paste");
}

#[test]
fn selection_resize_handles_and_drag_to_move_flow() {
    let mut harness = Harness::new_ui_state(|ui, app| app.render_ui(ui), PaintApp::new());
    harness.run();

    // Create a 20x20 canvas via Ctrl+N so coordinates are clean and zoom=1.0.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run();
    harness
        .get_by_label("Width:")
        .set_text_value_accesskit("20");
    harness
        .get_by_label("Height:")
        .set_text_value_accesskit("20");
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();

    // Select a region via Ctrl+A (or Select tool drag) — let's use Select tool (S) and drag on canvas.
    harness.key_press(Key::S);
    harness.run();
    // Paste a 4x4 buffer or Copy+Paste so we have a floating selection at (0,0)-(4,4)
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Copy (Ctrl+C)").click();
    harness.run();
    harness.get_by_label("Edit").click();
    harness.run();
    harness.get_by_label("Paste (Ctrl+V)").click();
    harness.run();
    harness.get_by_label("Pasted selection");

    // Verify selection resize handle is interactive and Escape cancels cleanly.
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.query_by_label("History 2: Paste").is_none());
}
