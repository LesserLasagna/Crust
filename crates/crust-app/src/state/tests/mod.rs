use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crust_core::{Canvas, Color, Point, Tool};

mod clipboard;
mod commands;
mod constrain;
mod omni_bar;
mod pixel_grid;
mod replace_document;
mod resize;
mod selection_resize;
mod settings;
mod text;
mod timeline;
mod transforms;
mod web_clipboard;
mod web_io;

use super::{
    ActiveModal, DEFAULT_CANVAS_HEIGHT, DEFAULT_CANVAS_WIDTH, DEFAULT_ZOOM, ExitAction,
    MAX_BRUSH_SIZE, MAX_ZOOM, MIN_BRUSH_SIZE, MIN_ZOOM, PaintAppState, PendingAction,
    PointerButton, ShortcutCommand, ZOOM_PRESETS, tool_label,
};

fn small_state(w: u32, h: u32) -> PaintAppState {
    PaintAppState::with_canvas(Canvas::new(w, h, Color::WHITE).unwrap())
}

fn unique_temp_path(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "crust_wi004_{name}_{}_{nanos}.png",
        std::process::id()
    ))
}

#[test]
fn defaults_and_initialization() {
    let state = PaintAppState::default();
    assert_eq!(state.canvas.width(), DEFAULT_CANVAS_WIDTH);
    assert_eq!(state.canvas.height(), DEFAULT_CANVAS_HEIGHT);
    assert!(!state.canvas.is_dirty());
    assert_eq!(state.tool, Tool::Pencil);
    assert_eq!(state.style.size, 1);
    assert!(!state.style.filled);
    assert_eq!(state.primary_color, Color::BLACK);
    assert_eq!(state.secondary_color, Color::WHITE);
    assert!((state.zoom - DEFAULT_ZOOM).abs() < f32::EPSILON);
    assert_eq!(state.modal, ActiveModal::None);
    assert!(state.texture_dirty);
    assert_eq!(state.exit_action, ExitAction::None);
}

#[test]
fn tool_switching_brush_clamping_and_colors() {
    let mut state = small_state(16, 16);

    // Switching tool cancels active shape preview cleanly
    state.set_tool(Tool::Rect);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.continue_stroke(Point::new(8, 8));
    assert!(state.drag.is_some());
    state.set_tool(Tool::Pencil);
    assert!(state.drag.is_none());
    assert!(!state.canvas.is_dirty());

    // Brush clamping
    state.set_brush_size(0);
    assert_eq!(state.style.size, MIN_BRUSH_SIZE);
    state.decrement_brush_size();
    assert_eq!(state.style.size, MIN_BRUSH_SIZE);
    state.set_brush_size(999);
    assert_eq!(state.style.size, MAX_BRUSH_SIZE);
    state.increment_brush_size();
    assert_eq!(state.style.size, MAX_BRUSH_SIZE);
    state.decrement_brush_size();
    assert_eq!(state.style.size, MAX_BRUSH_SIZE - 1);
    state.increment_brush_size();
    assert_eq!(state.style.size, MAX_BRUSH_SIZE);

    // Fill & colors
    state.set_filled(true);
    assert!(state.style.filled);
    state.set_primary_color(Color::RED);
    state.set_secondary_color(Color::BLUE);
    state.swap_colors();
    assert_eq!(state.primary_color, Color::BLUE);
    assert_eq!(state.secondary_color, Color::RED);
}

#[test]
fn zoom_clamping_and_coordinate_mapping() {
    let mut state = small_state(16, 16);

    // Zoom clamping & stepping
    state.set_zoom(f32::NAN);
    assert!((state.zoom - DEFAULT_ZOOM).abs() < f32::EPSILON);
    state.set_zoom(f32::INFINITY);
    assert!((state.zoom - DEFAULT_ZOOM).abs() < f32::EPSILON);
    state.set_zoom(0.01);
    assert!((state.zoom - MIN_ZOOM).abs() < f32::EPSILON);
    state.set_zoom(99.0);
    assert!((state.zoom - MAX_ZOOM).abs() < f32::EPSILON);

    state.reset_zoom();
    assert!((state.zoom - 1.0).abs() < f32::EPSILON);
    state.zoom_in();
    assert!((state.zoom - 2.0).abs() < f32::EPSILON);
    state.zoom_out();
    assert!((state.zoom - 1.0).abs() < f32::EPSILON);
    for _ in 0..ZOOM_PRESETS.len() {
        state.zoom_in();
    }
    assert!((state.zoom - MAX_ZOOM).abs() < f32::EPSILON);
    for _ in 0..ZOOM_PRESETS.len() {
        state.zoom_out();
    }
    assert!((state.zoom - MIN_ZOOM).abs() < f32::EPSILON);

    // Coordinate mapping
    state.set_zoom(2.0);
    assert_eq!(
        state.canvas_point_from_offset(5.9, 3.1),
        Some(Point::new(2, 1))
    );
    assert_eq!(
        state.canvas_point_from_offset(-1.0, 0.0),
        Some(Point::new(-1, 0))
    );
    assert_eq!(state.canvas_point_from_offset(f32::NAN, 0.0), None);
    assert_eq!(state.canvas_point_from_offset(0.0, f32::INFINITY), None);
    assert_eq!(state.canvas_point_from_offset(1e12, 0.0), None);

    state.set_cursor_pos(Some(Point::new(3, 4)));
    assert_eq!(state.cursor_pos, Some(Point::new(3, 4)));
    state.set_cursor_pos(Some(Point::new(16, 4)));
    assert_eq!(state.cursor_pos, None);
}

#[test]
fn drawing_drags_fill_eyedropper_and_deferred_shape_previews() {
    let mut state = small_state(12, 12);

    // Pencil drag commits continuous line and pushes 1 undo snapshot
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.continue_stroke(Point::new(4, 1));
    state.end_stroke();
    assert_eq!(state.history.undo_len(), 1);
    for x in 1..=4 {
        assert_eq!(state.canvas.get_pixel(x, 1), Some(Color::BLACK));
    }

    // Secondary button paints with secondary_color
    state.set_secondary_color(Color::RED);
    state.begin_stroke(Point::new(0, 0), PointerButton::Secondary);
    state.end_stroke();
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));

    // Eraser paints with secondary_color even on primary button
    state.set_tool(Tool::Eraser);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.end_stroke();
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));

    // Eyedropper samples primary & secondary without mutating canvas or history
    let hist_before = state.history.undo_len();
    state.set_tool(Tool::Eyedropper);
    state.begin_stroke(Point::new(2, 1), PointerButton::Primary);
    assert_eq!(state.primary_color, Color::BLACK);
    state.begin_stroke(Point::new(0, 0), PointerButton::Secondary);
    assert_eq!(state.secondary_color, Color::RED);
    assert_eq!(state.history.undo_len(), hist_before);

    // Fill: same-color & out-of-bounds are no-ops; different color pushes history
    state.set_tool(Tool::Fill);
    state.set_primary_color(Color::WHITE);
    state.begin_stroke(Point::new(10, 10), PointerButton::Primary);
    state.begin_stroke(Point::new(99, 99), PointerButton::Primary);
    assert_eq!(state.history.undo_len(), hist_before);

    state.set_primary_color(Color::GREEN);
    state.begin_stroke(Point::new(10, 10), PointerButton::Primary);
    assert_eq!(state.history.undo_len(), hist_before + 1);
    assert_eq!(state.canvas.get_pixel(10, 10), Some(Color::GREEN));

    // Shape previews (Line, Rect, Ellipse) do not mutate canvas until end_stroke
    state.canvas.mark_clean();
    for shape_tool in [Tool::Line, Tool::Rect, Tool::Ellipse] {
        state.set_tool(shape_tool);
        state.set_primary_color(Color::BLUE);
        state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
        state.continue_stroke(Point::new(8, 8));

        assert!(!state.canvas.is_dirty());
        let before_rgba = state.canvas.as_rgba().to_vec();
        let preview_rgba = state.display_rgba().to_vec();
        assert_ne!(preview_rgba, before_rgba);

        // Cancel discards preview without mutating canvas
        state.cancel_stroke();
        assert!(!state.canvas.is_dirty());
        assert_eq!(state.display_rgba(), before_rgba.as_slice());

        // Commit writes shape and pushes 1 undo snapshot
        let undo_before = state.history.undo_len();
        state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
        state.continue_stroke(Point::new(8, 8));
        state.end_stroke();
        assert!(state.canvas.is_dirty());
        assert_eq!(state.history.undo_len(), undo_before + 1);
        state.canvas.mark_clean();
    }
}

#[test]
fn undo_redo_clear_and_new_resize_modals() {
    let mut state = small_state(4, 4);
    state.set_secondary_color(Color::YELLOW);
    state.clear_canvas();
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::YELLOW));
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::WHITE));
    assert!(state.redo());
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::YELLOW));
    assert!(!state.redo());

    // NewCanvas invalid then valid
    state.open_new_modal();
    if let ActiveModal::NewCanvas {
        width_text,
        height_text,
        ..
    } = &mut state.modal
    {
        *width_text = "0".to_owned();
        *height_text = "abc".to_owned();
    }
    state.confirm_new_canvas();
    assert!(matches!(
        state.modal,
        ActiveModal::NewCanvas { error: Some(_), .. }
    ));

    if let ActiveModal::NewCanvas {
        width_text,
        height_text,
        ..
    } = &mut state.modal
    {
        *width_text = "6".to_owned();
        *height_text = "5".to_owned();
    }
    state.confirm_new_canvas();
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.canvas.width(), 6);
    assert_eq!(state.canvas.height(), 5);
    assert!(!state.history.can_undo());
}

#[test]
fn resize_modal_noop_invalid_and_undoable() {
    let mut state = small_state(6, 5);

    // ResizeCanvas: same-size no-op, invalid error, valid undoable resize
    state.open_resize_modal();
    state.confirm_resize_canvas();
    assert_eq!(state.modal, ActiveModal::None);
    assert!(!state.history.can_undo());

    state.open_resize_modal();
    if let ActiveModal::ResizeCanvas { width_text, .. } = &mut state.modal {
        *width_text = "0".to_owned();
    }
    state.confirm_resize_canvas();
    assert!(matches!(
        state.modal,
        ActiveModal::ResizeCanvas { error: Some(_), .. }
    ));
    assert!(!state.history.can_undo());

    if let ActiveModal::ResizeCanvas {
        width_text,
        height_text,
        ..
    } = &mut state.modal
    {
        *width_text = "8".to_owned();
        *height_text = "7".to_owned();
    }
    state.confirm_resize_canvas();
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.canvas.width(), 8);
    assert_eq!(state.canvas.height(), 7);
    assert!(state.undo());
    assert_eq!(state.canvas.width(), 6);
}

fn verify_open_modal_errors(state: &mut PaintAppState, missing: &std::path::Path) {
    state.open_load_modal();
    if let ActiveModal::OpenPath { path_text, .. } = &mut state.modal {
        *path_text = String::new();
    }
    state.confirm_open_path();
    assert!(matches!(
        state.modal,
        ActiveModal::OpenPath { error: Some(_), .. }
    ));

    if let ActiveModal::OpenPath { path_text, .. } = &mut state.modal {
        *path_text = missing.display().to_string();
    }
    state.confirm_open_path();
    assert!(matches!(
        state.modal,
        ActiveModal::OpenPath { error: Some(_), .. }
    ));
}

#[test]
fn save_as_save_and_open_png_modal_flows() {
    let mut state = small_state(6, 5);

    // Save when active_path is None opens SaveAsPath modal
    state.save();
    assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));
    if let ActiveModal::SaveAsPath { path_text, .. } = &mut state.modal {
        *path_text = "   ".to_owned();
    }
    state.confirm_save_as_path();
    assert!(matches!(
        state.modal,
        ActiveModal::SaveAsPath { error: Some(_), .. }
    ));

    let path = unique_temp_path("flow");
    if let ActiveModal::SaveAsPath { path_text, .. } = &mut state.modal {
        *path_text = path.display().to_string();
    }
    state.confirm_save_as_path();
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.active_path.as_ref(), Some(&path));
    assert!(!state.canvas.is_dirty());

    // Edit marks dirty (◆ modified in status bar, * in window title), direct save clears dirty
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.end_stroke();
    assert!(state.canvas.is_dirty());
    assert!(state.status_bar_summary().contains("◆ modified"));
    assert!(state.window_title().contains('*'));
    state.save();
    assert!(!state.canvas.is_dirty());
    assert!(state.status_bar_summary().contains("✔ clean"));

    // OpenPath modal error cases & valid load
    let missing = unique_temp_path("missing");
    verify_open_modal_errors(&mut state, &missing);

    if let ActiveModal::OpenPath { path_text, .. } = &mut state.modal {
        *path_text = path.display().to_string();
    }
    state.confirm_open_path();
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::BLACK));
    assert!(!state.history.can_undo());

    std::fs::remove_file(&path).unwrap();
}

#[test]
fn status_bar_and_tool_labels() {
    let mut state = small_state(10, 20);
    state.set_cursor_pos(Some(Point::new(3, 7)));
    let summary = state.status_bar_summary();
    assert_eq!(
        summary,
        "(3, 7) · 10x20 · Pencil (1 px) · 100% · Untitled · ✔ clean"
    );
    assert!(!summary.contains('*'));
    assert!(!summary.contains(" | "));
    let version = crust_core::version::release_version();
    assert_eq!(state.window_title(), format!("Untitled - Crust v{version}"));

    state.set_cursor_pos(None);
    assert!(state.status_bar_summary().contains("(-, -) · 10x20"));

    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.end_stroke();
    assert_eq!(
        state.status_bar_summary(),
        "(-, -) · 10x20 · Pencil (1 px) · 100% · Untitled · ◆ modified"
    );
    assert_eq!(
        state.window_title(),
        format!("Untitled* - Crust v{version}")
    );

    state.active_path = Some(PathBuf::from("/tmp/sprite.png"));
    assert_eq!(
        state.window_title(),
        format!("sprite.png* - Crust v{version}")
    );
    state.active_path = Some(PathBuf::from("/tmp/   "));
    assert_eq!(state.window_title(), format!("   * - Crust v{version}"));
    state.active_path = None;

    for (tool, expected) in [
        (Tool::Pencil, "Pencil"),
        (Tool::Eraser, "Eraser"),
        (Tool::Fill, "Fill"),
        (Tool::Line, "Line"),
        (Tool::Rect, "Rect"),
        (Tool::Ellipse, "Ellipse"),
        (Tool::Eyedropper, "Eyedropper"),
        (Tool::Select, "Select"),
        (Tool::Text, "Text"),
    ] {
        assert_eq!(tool_label(tool), expected);
        state.handle_shortcut(ShortcutCommand::SelectTool(tool));
        assert_eq!(state.tool, tool);
    }
}

#[test]
fn shortcuts_and_modal_suppression() {
    let mut state = small_state(10, 20);
    state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Eyedropper));

    state.handle_shortcut(ShortcutCommand::IncreaseBrushSize);
    assert_eq!(state.style.size, 2);
    state.handle_shortcut(ShortcutCommand::DecreaseBrushSize);
    assert_eq!(state.style.size, 1);

    state.handle_shortcut(ShortcutCommand::ZoomIn);
    assert!((state.zoom - 2.0).abs() < f32::EPSILON);
    state.handle_shortcut(ShortcutCommand::ZoomOut);
    assert!((state.zoom - 1.0).abs() < f32::EPSILON);
    state.handle_shortcut(ShortcutCommand::ZoomIn);
    state.handle_shortcut(ShortcutCommand::ResetZoom);
    assert!((state.zoom - 1.0).abs() < f32::EPSILON);

    state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Pencil));
    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.end_stroke();
    state.handle_shortcut(ShortcutCommand::Undo);
    assert!(!state.canvas.is_dirty());
    state.handle_shortcut(ShortcutCommand::Redo);
    assert!(state.canvas.is_dirty());
    state.canvas.mark_clean();

    // Modal open suppresses tool/zoom/edit shortcuts, except CancelOrCloseModal
    state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Eyedropper));
    state.handle_shortcut(ShortcutCommand::New);
    assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));
    state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Pencil));
    assert_eq!(state.tool, Tool::Eyedropper);
    state.handle_shortcut(ShortcutCommand::ZoomIn);
    assert!((state.zoom - 1.0).abs() < f32::EPSILON);
    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert_eq!(state.modal, ActiveModal::None);

    state.handle_shortcut(ShortcutCommand::Open);
    assert!(matches!(state.modal, ActiveModal::OpenPath { .. }));
    state.close_modal();
    state.handle_shortcut(ShortcutCommand::SaveAs);
    assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));
    state.close_modal();
    state.handle_shortcut(ShortcutCommand::Save);
    assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));
}

fn select_rect(state: &mut PaintAppState, start: Point, end: Point) {
    state.set_tool(Tool::Select);
    state.begin_stroke(start, PointerButton::Primary);
    state.continue_stroke(end);
    state.end_stroke();
}

fn drag_move(state: &mut PaintAppState, from: Point, to: Point) {
    state.begin_stroke(from, PointerButton::Primary);
    state.continue_stroke(to);
    state.end_stroke();
}

#[test]
fn rectangular_selection_escape_restores_pre_move_canvas() {
    let mut state = small_state(10, 10);
    assert!(state.canvas.set_pixel(2, 2, Color::RED));
    assert!(state.canvas.set_pixel(3, 2, Color::GREEN));
    state.canvas.mark_clean();
    state.set_secondary_color(Color::YELLOW);

    state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Select));
    assert_eq!(state.tool, Tool::Select);
    state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    state.continue_stroke(Point::new(3, 3));
    assert_eq!(state.selection_outline_rect(), Some((2, 2, 2, 2)));
    state.end_stroke();
    assert!(state.selection.as_ref().unwrap().floating.is_none());

    state.begin_stroke(Point::new(0, 0), PointerButton::Secondary);
    assert!(state.selection.is_some());

    let undo_before = state.history.undo_len();
    drag_move(&mut state, Point::new(2, 2), Point::new(6, 5));
    assert_eq!(state.history.undo_len(), undo_before);
    assert_eq!(state.selection_outline_rect(), Some((6, 5, 2, 2)));
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::YELLOW));
    let preview = Canvas::from_rgba(10, 10, state.display_rgba().to_vec()).unwrap();
    assert_eq!(preview.get_pixel(6, 5), Some(Color::RED));
    assert_eq!(preview.get_pixel(7, 5), Some(Color::GREEN));

    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert!(state.selection.is_none());
    assert!(!state.canvas.is_dirty());
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(6, 5), Some(Color::WHITE));
}

#[test]
fn rectangular_selection_commit_on_click_outside_and_undo_redo() {
    let mut state = small_state(10, 10);
    assert!(state.canvas.set_pixel(2, 2, Color::RED));
    assert!(state.canvas.set_pixel(3, 3, Color::BLACK));
    state.set_secondary_color(Color::YELLOW);

    select_rect(&mut state, Point::new(2, 2), Point::new(3, 3));
    drag_move(&mut state, Point::new(2, 2), Point::new(5, 5));
    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.end_stroke();
    assert!(state.selection.is_none());
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::YELLOW));
    assert_eq!(state.canvas.get_pixel(5, 5), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(6, 6), Some(Color::BLACK));

    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 5), Some(Color::WHITE));
    assert!(state.redo());
    assert_eq!(state.canvas.get_pixel(2, 2), Some(Color::YELLOW));
    assert_eq!(state.canvas.get_pixel(5, 5), Some(Color::RED));
}

#[test]
fn selection_commit_on_enter_and_tool_switch() {
    let mut state = small_state(10, 10);
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    select_rect(&mut state, Point::new(1, 1), Point::new(2, 2));
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.continue_stroke(Point::new(4, 4));
    state.end_stroke();
    state.handle_shortcut(ShortcutCommand::ConfirmSelection);
    assert!(state.selection.is_none());
    assert_eq!(state.canvas.get_pixel(4, 4), Some(Color::RED));

    select_rect(&mut state, Point::new(4, 4), Point::new(5, 5));
    state.begin_stroke(Point::new(4, 4), PointerButton::Primary);
    state.continue_stroke(Point::new(7, 7));
    state.end_stroke();
    state.set_tool(Tool::Pencil);
    assert!(state.selection.is_none());
    assert_eq!(state.canvas.get_pixel(7, 7), Some(Color::RED));
}

#[test]
fn selection_copy_paste_and_modal_suppression() {
    let mut state = small_state(8, 8);
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    assert!(state.canvas.set_pixel(2, 2, Color::BLACK));

    // No-op cut/paste/delete/crop when no selection or clipboard
    state.cut_selection();
    state.paste_selection();
    state.delete_selection();
    state.crop_to_selection();

    select_rect(&mut state, Point::new(1, 1), Point::new(2, 2));
    state.handle_shortcut(ShortcutCommand::Copy);
    assert!(state.clipboard.is_some());

    // Modal suppresses Copy/Cut/Paste/Delete/Select shortcut
    state.open_new_modal();
    state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Pencil));
    state.handle_shortcut(ShortcutCommand::DeleteSelection);
    state.handle_shortcut(ShortcutCommand::Cut);
    state.handle_shortcut(ShortcutCommand::Paste);
    assert_eq!(state.tool, Tool::Select);
    assert!(state.selection.is_some());
    state.close_modal();

    state.set_tool(Tool::Pencil);
    state.handle_shortcut(ShortcutCommand::Paste);
    assert_eq!(state.tool, Tool::Select);
    assert_eq!(state.selection_outline_rect(), Some((0, 0, 2, 2)));
    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.continue_stroke(Point::new(4, 4));
    state.end_stroke();
    state.handle_shortcut(ShortcutCommand::ConfirmSelection);
    assert_eq!(state.canvas.get_pixel(4, 4), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 5), Some(Color::BLACK));
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(4, 4), Some(Color::WHITE));
}

#[test]
fn selection_cut_and_delete_with_undo() {
    let mut state = small_state(8, 8);
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    assert!(state.canvas.set_pixel(2, 2, Color::BLACK));
    state.set_secondary_color(Color::LIGHT_GRAY);

    // Cut clears origin and populates clipboard; Undo restores
    select_rect(&mut state, Point::new(1, 1), Point::new(2, 2));
    state.handle_shortcut(ShortcutCommand::Cut);
    assert!(state.selection.is_none());
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::LIGHT_GRAY));
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));

    // Delete clears stationary selection; Undo restores
    select_rect(&mut state, Point::new(1, 1), Point::new(2, 2));
    state.handle_shortcut(ShortcutCommand::DeleteSelection);
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::LIGHT_GRAY));
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));

    // Delete on moved floating selection records origin snapshot for Undo
    select_rect(&mut state, Point::new(1, 1), Point::new(2, 2));
    drag_move(&mut state, Point::new(1, 1), Point::new(4, 4));
    state.delete_selection();
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::LIGHT_GRAY));
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
}

#[test]
fn selection_crop_and_clear_canvas_with_undo() {
    let mut state = small_state(8, 8);
    assert!(state.canvas.set_pixel(1, 1, Color::RED));
    assert!(state.canvas.set_pixel(2, 2, Color::BLACK));
    state.set_secondary_color(Color::LIGHT_GRAY);

    // Crop stationary selection shrinks canvas and Undo restores original dimensions
    select_rect(&mut state, Point::new(1, 1), Point::new(2, 2));
    state.crop_to_selection();
    assert!(state.selection.is_none());
    assert_eq!(state.canvas.width(), 2);
    assert_eq!(state.canvas.height(), 2);
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::BLACK));
    assert!(state.undo());
    assert_eq!(state.canvas.width(), 8);
    assert_eq!(state.canvas.height(), 8);

    // Crop floating selection commits float into cropped dimensions with 1 undo step
    select_rect(&mut state, Point::new(1, 1), Point::new(2, 2));
    drag_move(&mut state, Point::new(1, 1), Point::new(5, 5));
    state.crop_to_selection();
    assert_eq!(state.canvas.width(), 2);
    assert_eq!(state.canvas.height(), 2);
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert!(state.undo());
    assert_eq!(state.canvas.width(), 8);
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));

    // Clear canvas while floating restores origin before pushing history
    select_rect(&mut state, Point::new(1, 1), Point::new(2, 2));
    drag_move(&mut state, Point::new(1, 1), Point::new(4, 4));
    state.clear_canvas();
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::LIGHT_GRAY));
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));
}

fn mark_canvas_dirty(state: &mut PaintAppState) {
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.end_stroke();
    assert!(state.canvas.is_dirty());
}

fn trigger_pending_request(state: &mut PaintAppState, action: PendingAction) {
    match action {
        PendingAction::NewCanvas => state.request_new_canvas(),
        PendingAction::OpenPath => state.request_open_path(),
        PendingAction::OpenDropped => {
            let png = Canvas::new(2, 2, Color::WHITE)
                .unwrap()
                .to_png_bytes()
                .unwrap();
            state.request_open_dropped_png("dropped.png".to_owned(), png);
        }
        PendingAction::Quit => state.request_quit(),
        PendingAction::RestartForUpdate => {
            state.request_update_restart(PathBuf::from("/tmp/crust-updated"));
        }
        PendingAction::ReloadForUpdate => state.request_update_reload(),
    }
}

fn assert_pending_action_executed(state: &PaintAppState, action: PendingAction) {
    match action {
        PendingAction::NewCanvas => {
            assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));
            assert_eq!(state.exit_action, ExitAction::None);
        }
        PendingAction::OpenPath => {
            assert!(matches!(state.modal, ActiveModal::OpenPath { .. }));
            assert_eq!(state.exit_action, ExitAction::None);
        }
        PendingAction::OpenDropped => {
            assert_eq!(state.modal, ActiveModal::None);
            assert_eq!(state.exit_action, ExitAction::None);
            assert!(!state.canvas.is_dirty());
        }
        PendingAction::Quit => {
            assert_eq!(state.modal, ActiveModal::None);
            assert_eq!(state.exit_action, ExitAction::Quit);
        }
        PendingAction::RestartForUpdate => {
            assert_eq!(state.modal, ActiveModal::None);
            assert_eq!(
                state.exit_action,
                ExitAction::Restart(PathBuf::from("/tmp/crust-updated"))
            );
        }
        PendingAction::ReloadForUpdate => {
            assert_eq!(state.modal, ActiveModal::None);
            assert!(state.should_reload_web);
        }
    }
}

#[test]
fn clean_canvas_bypasses_unsaved_confirmation() {
    for action in [
        PendingAction::NewCanvas,
        PendingAction::OpenPath,
        PendingAction::Quit,
    ] {
        let mut state = small_state(8, 8);
        assert!(!state.canvas.is_dirty());
        trigger_pending_request(&mut state, action);
        assert_eq!(state.pending_after_save, None);
        assert_pending_action_executed(&state, action);
    }

    let mut shortcut_state = small_state(8, 8);
    shortcut_state.handle_shortcut(ShortcutCommand::New);
    assert!(matches!(
        shortcut_state.modal,
        ActiveModal::NewCanvas { .. }
    ));
    shortcut_state.close_modal();
    shortcut_state.handle_shortcut(ShortcutCommand::Open);
    assert!(matches!(shortcut_state.modal, ActiveModal::OpenPath { .. }));
}

#[test]
fn dirty_canvas_confirm_unsaved_cancel_preserves_edits_and_cancels_drag() {
    for action in [
        PendingAction::NewCanvas,
        PendingAction::OpenPath,
        PendingAction::Quit,
    ] {
        let mut state = small_state(8, 8);
        mark_canvas_dirty(&mut state);
        state.set_tool(Tool::Rect);
        state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
        state.continue_stroke(Point::new(4, 4));
        assert!(state.drag.is_some());

        trigger_pending_request(&mut state, action);
        assert!(state.drag.is_none());
        assert_eq!(state.modal, ActiveModal::ConfirmUnsaved { action });
        assert_eq!(state.pending_after_save, None);

        state.confirm_unsaved_cancel();
        assert_eq!(state.modal, ActiveModal::None);
        assert_eq!(state.pending_after_save, None);
        assert!(state.canvas.is_dirty());
        assert_eq!(state.exit_action, ExitAction::None);
    }

    // Escape (CancelOrCloseModal) cancels ConfirmUnsaved and suppresses other shortcuts
    let mut state = small_state(8, 8);
    mark_canvas_dirty(&mut state);
    state.handle_shortcut(ShortcutCommand::New);
    assert_eq!(
        state.modal,
        ActiveModal::ConfirmUnsaved {
            action: PendingAction::NewCanvas
        }
    );
    state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Eraser));
    assert_eq!(state.tool, Tool::Pencil);
    state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
    assert_eq!(state.modal, ActiveModal::None);
    assert!(state.canvas.is_dirty());

    // ConfirmUnsaved handlers no-op when another modal or None is active
    state.confirm_unsaved_save();
    state.confirm_unsaved_discard();
    state.confirm_unsaved_cancel();
    assert_eq!(state.modal, ActiveModal::None);
}

#[test]
fn confirm_unsaved_discard_executes_pending_actions_immediately() {
    for action in [
        PendingAction::NewCanvas,
        PendingAction::OpenPath,
        PendingAction::Quit,
    ] {
        let mut state = small_state(8, 8);
        mark_canvas_dirty(&mut state);
        trigger_pending_request(&mut state, action);
        assert_eq!(state.modal, ActiveModal::ConfirmUnsaved { action });

        state.confirm_unsaved_discard();
        assert_eq!(state.pending_after_save, None);
        assert!(state.canvas.is_dirty());
        assert_pending_action_executed(&state, action);
    }
}

#[test]
fn confirm_unsaved_save_with_active_path_writes_png_and_continues() {
    for (idx, action) in [
        PendingAction::NewCanvas,
        PendingAction::OpenPath,
        PendingAction::Quit,
    ]
    .into_iter()
    .enumerate()
    {
        let path = unique_temp_path(&format!("unsaved_saved_{idx}"));
        let mut state = small_state(6, 6);
        state.active_path = Some(path.clone());
        mark_canvas_dirty(&mut state);

        trigger_pending_request(&mut state, action);
        assert_eq!(state.modal, ActiveModal::ConfirmUnsaved { action });

        state.confirm_unsaved_save();
        assert!(!state.canvas.is_dirty());
        assert_eq!(state.pending_after_save, None);
        assert_pending_action_executed(&state, action);
        assert!(path.exists());
        std::fs::remove_file(&path).unwrap();
    }

    // Write failure keeps ConfirmUnsaved open and retains dirty edits + status error
    let mut bad_state = small_state(6, 6);
    bad_state.active_path = Some(PathBuf::from("/nonexistent_crust_dir/unwritable.png"));
    mark_canvas_dirty(&mut bad_state);
    bad_state.request_quit();
    bad_state.confirm_unsaved_save();
    assert_eq!(
        bad_state.modal,
        ActiveModal::ConfirmUnsaved {
            action: PendingAction::Quit
        }
    );
    assert!(bad_state.canvas.is_dirty());
    assert_eq!(bad_state.exit_action, ExitAction::None);
    assert_ne!(bad_state.status_message, "");
}

fn submit_save_as_path(state: &mut PaintAppState, path: &str) {
    if let ActiveModal::SaveAsPath { path_text, .. } = &mut state.modal {
        *path_text = path.to_owned();
    }
    state.confirm_save_as_path();
}

#[test]
fn confirm_unsaved_save_untitled_routes_through_save_as_and_continues() {
    for (idx, action) in [
        PendingAction::NewCanvas,
        PendingAction::OpenPath,
        PendingAction::Quit,
    ]
    .into_iter()
    .enumerate()
    {
        let mut state = small_state(6, 6);
        mark_canvas_dirty(&mut state);
        trigger_pending_request(&mut state, action);
        state.confirm_unsaved_save();

        assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));
        assert_eq!(state.pending_after_save, Some(action));

        // Validation error and I/O error both retain pending_after_save
        for bad_path in ["   ", "/nonexistent_crust_dir/fail.png"] {
            submit_save_as_path(&mut state, bad_path);
            assert!(matches!(
                state.modal,
                ActiveModal::SaveAsPath { error: Some(_), .. }
            ));
            assert_eq!(state.pending_after_save, Some(action));
        }

        // Valid save executes deferred action and clears pending_after_save
        let path = unique_temp_path(&format!("unsaved_untitled_{idx}"));
        submit_save_as_path(&mut state, &path.display().to_string());
        assert!(!state.canvas.is_dirty());
        assert_eq!(state.active_path.as_ref(), Some(&path));
        assert_eq!(state.pending_after_save, None);
        assert_pending_action_executed(&state, action);
        assert!(path.exists());
        std::fs::remove_file(&path).unwrap();
    }
}

#[test]
fn cancel_save_as_and_direct_modal_openers_clear_pending_after_save() {
    // Cancelling SaveAsPath clears pending_after_save and does not execute action
    let mut state = small_state(6, 6);
    mark_canvas_dirty(&mut state);
    state.request_quit();
    state.confirm_unsaved_save();
    assert_eq!(state.pending_after_save, Some(PendingAction::Quit));
    state.close_modal();
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.pending_after_save, None);
    assert_eq!(state.exit_action, ExitAction::None);
    assert!(state.canvas.is_dirty());

    // Direct modal openers clear any stale pending_after_save
    state.pending_after_save = Some(PendingAction::Quit);
    state.open_new_modal();
    assert_eq!(state.pending_after_save, None);
    state.pending_after_save = Some(PendingAction::Quit);
    state.open_resize_modal();
    assert_eq!(state.pending_after_save, None);
    state.pending_after_save = Some(PendingAction::Quit);
    state.open_load_modal();
    assert_eq!(state.pending_after_save, None);
    state.pending_after_save = Some(PendingAction::Quit);
    state.open_save_as_modal();
    assert_eq!(state.pending_after_save, None);
    state.close_modal();
}

#[test]
fn non_document_overlays_preserve_pending_actions_on_open_and_close() {
    let mut state = small_state(6, 6);
    for opener in [
        PaintAppState::open_settings_modal,
        PaintAppState::open_about_modal,
        PaintAppState::open_check_updates_modal,
    ] {
        state.pending_after_save = Some(PendingAction::OpenDropped);
        state.pending_dropped_file = Some(("drop.png".to_owned(), vec![1, 2, 3]));
        opener(&mut state);
        assert!(state.modal.is_non_document());
        assert_eq!(state.pending_after_save, Some(PendingAction::OpenDropped));
        assert!(state.pending_dropped_file.is_some());
        state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
        assert_eq!(state.modal, ActiveModal::None);
        assert_eq!(state.pending_after_save, Some(PendingAction::OpenDropped));
        assert!(state.pending_dropped_file.is_some());
        // Direct close_modal also preserves deferred state for non-document overlays.
        opener(&mut state);
        state.close_modal();
        assert_eq!(state.modal, ActiveModal::None);
        assert_eq!(state.pending_after_save, Some(PendingAction::OpenDropped));
        assert!(state.pending_dropped_file.is_some());
    }
    state.pending_after_save = None;
    state.pending_dropped_file = None;
}

#[test]
fn background_save_keeps_non_document_overlays_unless_pending() {
    for opener in [
        PaintAppState::open_settings_modal,
        PaintAppState::open_about_modal,
        PaintAppState::open_check_updates_modal,
    ] {
        let mut state = small_state(8, 8);
        opener(&mut state);
        assert!(state.modal.is_non_document());
        state.finish_external_save("draft.png", Ok(()));
        assert!(state.modal.is_non_document());
        assert_eq!(state.pending_after_save, None);

        state.pending_after_save = Some(PendingAction::NewCanvas);
        state.finish_external_save("draft.png", Ok(()));
        assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));
        assert_eq!(state.pending_after_save, None);
    }
}

#[test]
fn help_modals_preserve_text_draft_and_document_dialogs() {
    let mut state = small_state(16, 16);

    // Help modals must not clobber open document dialogs or pending continuations.
    mark_canvas_dirty(&mut state);
    state.request_quit();
    state.confirm_unsaved_save();
    assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));
    assert_eq!(state.pending_after_save, Some(PendingAction::Quit));
    state.open_about_modal();
    state.open_check_updates_modal();
    assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));
    assert_eq!(state.pending_after_save, Some(PendingAction::Quit));
    state.close_modal();

    // Help modals preserve an unplaced Place Text draft cleanly.
    state.set_tool(Tool::Text);
    state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    state.set_text_entry_text("draft");
    assert!(state.text_entry.is_some());
    state.open_about_modal();
    assert_eq!(state.modal, ActiveModal::About);
    assert_eq!(
        state.text_entry.as_ref().map(|entry| entry.text.as_str()),
        Some("draft")
    );
    state.open_check_updates_modal();
    assert_eq!(state.modal, ActiveModal::CheckUpdates);
    state.close_modal();
    assert_eq!(
        state.text_entry.as_ref().map(|entry| entry.text.as_str()),
        Some("draft")
    );
}

#[test]
fn update_confirm_unsaved_guards_and_preserves_unplaced_text_entry() {
    // Clean canvas with non-empty unplaced text draft prompts ConfirmUnsaved on RestartForUpdate
    // and preserves the draft if cancelled, clearing it only when discarded.
    let mut state = small_state(16, 16);
    assert!(!state.canvas.is_dirty());
    state.set_tool(Tool::Text);
    state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    state.set_text_entry_text("draft");

    state.request_update_restart(PathBuf::from("/tmp/crust-next"));
    assert_eq!(
        state.modal,
        ActiveModal::ConfirmUnsaved {
            action: PendingAction::RestartForUpdate
        }
    );
    assert_eq!(
        state.text_entry.as_ref().map(|entry| entry.text.as_str()),
        Some("draft")
    );
    assert_eq!(state.exit_action, ExitAction::None);

    state.confirm_unsaved_cancel();
    assert_eq!(state.modal, ActiveModal::None);
    assert_eq!(state.exit_action, ExitAction::None);
    assert_eq!(state.pending_update_exe, None);
    assert_eq!(
        state.text_entry.as_ref().map(|entry| entry.text.as_str()),
        Some("draft")
    );

    // ReloadForUpdate on clean canvas with unplaced text also guards and preserves on cancel.
    state.request_update_reload();
    assert_eq!(
        state.modal,
        ActiveModal::ConfirmUnsaved {
            action: PendingAction::ReloadForUpdate
        }
    );
    state.confirm_unsaved_cancel();
    assert!(!state.should_reload_web);
    assert_eq!(
        state.text_entry.as_ref().map(|entry| entry.text.as_str()),
        Some("draft")
    );

    // Discarding proceeds and clears the open text draft.
    state.request_update_restart(PathBuf::from("/tmp/crust-next"));
    state.confirm_unsaved_discard();
    assert!(state.text_entry.is_none());
    assert_eq!(
        state.exit_action,
        ExitAction::Restart(PathBuf::from("/tmp/crust-next"))
    );
}

#[test]
fn update_confirm_unsaved_guards_floating_selection() {
    let mut state = small_state(16, 16);
    assert!(!state.canvas.is_dirty());
    let placed = Canvas::new(4, 4, Color::RED)
        .unwrap()
        .to_png_bytes()
        .unwrap();
    state.place_png_bytes(&placed).unwrap();
    assert!(!state.canvas.is_dirty());
    assert!(
        state
            .selection
            .as_ref()
            .is_some_and(|s| s.floating.is_some())
    );

    state.request_update_restart(PathBuf::from("/tmp/crust-next"));
    assert_eq!(
        state.modal,
        ActiveModal::ConfirmUnsaved {
            action: PendingAction::RestartForUpdate
        }
    );
    state.confirm_unsaved_cancel();
    assert!(
        state
            .selection
            .as_ref()
            .is_some_and(|s| s.floating.is_some())
    );

    state.request_update_reload();
    assert_eq!(
        state.modal,
        ActiveModal::ConfirmUnsaved {
            action: PendingAction::ReloadForUpdate
        }
    );
    state.confirm_unsaved_cancel();
    assert!(!state.should_reload_web);
    assert!(
        state
            .selection
            .as_ref()
            .is_some_and(|s| s.floating.is_some())
    );
}
