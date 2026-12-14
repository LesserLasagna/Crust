use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crust_core::{Canvas, Color, Point, Tool};

use super::{
    ActiveModal, DEFAULT_CANVAS_HEIGHT, DEFAULT_CANVAS_WIDTH, DEFAULT_ZOOM, MAX_BRUSH_SIZE,
    MAX_ZOOM, MIN_BRUSH_SIZE, MIN_ZOOM, PaintAppState, PointerButton, ShortcutCommand,
    ZOOM_PRESETS, tool_label,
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
    assert!(!state.should_quit);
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
    assert_eq!(state.window_title(), "Untitled - Crust");

    state.set_cursor_pos(None);
    assert!(state.status_bar_summary().contains("(-, -) · 10x20"));

    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.end_stroke();
    assert_eq!(
        state.status_bar_summary(),
        "(-, -) · 10x20 · Pencil (1 px) · 100% · Untitled · ◆ modified"
    );
    assert_eq!(state.window_title(), "Untitled* - Crust");

    for (tool, expected) in [
        (Tool::Pencil, "Pencil"),
        (Tool::Eraser, "Eraser"),
        (Tool::Fill, "Fill"),
        (Tool::Line, "Line"),
        (Tool::Rect, "Rect"),
        (Tool::Ellipse, "Ellipse"),
        (Tool::Eyedropper, "Eyedropper"),
        (Tool::Select, "Select"),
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

    // No-op clipboard/crop when no selection or clipboard
    state.cut_selection();
    state.copy_selection();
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
