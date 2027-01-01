//! Parity and telemetry tests verifying loopback HTTP handlers delegate to `PaintAppState`.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crust_core::{
    BrushTip, Canvas, Color, FillMode, ImageTransform, Point, ResizeMode, SelectionRect, ShapeKind,
    ShapeParams, StrokeStyle, TextAlign, TextStyle, Tool, font_size_for_scale,
};
use serde_json::{Value, json};

use super::handlers::{execute_command, parse_route};
use crate::state::{ActiveModal, ActiveSelection, PaintAppState, PointerButton};
use crate::telemetry::{Event, capture_test_events};

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "crust-api-delegation-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn call_api(state: &mut PaintAppState, method: &str, path: &str, body: &Value) -> u16 {
    let raw = serde_json::to_vec(body).unwrap();
    let cmd = parse_route(method, path, &raw).unwrap();
    execute_command(state, cmd).status
}

fn assert_state_parity(http: &PaintAppState, local: &PaintAppState, context: &str) {
    assert_eq!(
        (http.canvas.width(), http.canvas.height()),
        (local.canvas.width(), local.canvas.height()),
        "{context}: dimensions"
    );
    assert_eq!(
        http.canvas.as_rgba(),
        local.canvas.as_rgba(),
        "{context}: pixels"
    );
    assert_eq!(
        (http.canvas.is_dirty(), &http.active_path),
        (local.canvas.is_dirty(), &local.active_path),
        "{context}: dirty/path"
    );
    assert_eq!(
        (http.history.undo_len(), http.history.redo_len()),
        (local.history.undo_len(), local.history.redo_len()),
        "{context}: history"
    );
    assert_eq!(
        (
            http.document_generation,
            http.startup_canvas_pending_limit_check,
        ),
        (
            local.document_generation,
            local.startup_canvas_pending_limit_check,
        ),
        "{context}: document metadata"
    );
    assert_eq!(
        (http.tool, http.primary_color, http.secondary_color),
        (local.tool, local.primary_color, local.secondary_color),
        "{context}: tool/colors"
    );
    assert_eq!(
        (http.selection_outline_rect(), &http.status_message),
        (local.selection_outline_rect(), &local.status_message),
        "{context}: selection/status"
    );
    assert_eq!(
        (http.style, http.font_size),
        (local.style, local.font_size),
        "{context}: style/font_size"
    );
}

fn paired_states(width: u32, height: u32, fill: Color) -> (PaintAppState, PaintAppState) {
    (
        PaintAppState::with_canvas(Canvas::new(width, height, fill).unwrap()),
        PaintAppState::with_canvas(Canvas::new(width, height, fill).unwrap()),
    )
}

fn seed_selection(state: &mut PaintAppState, x: u32, y: u32, width: u32, height: u32) {
    state.selection = Some(ActiveSelection {
        bounds: SelectionRect {
            x,
            y,
            width,
            height,
        },
        floating: None,
    });
}

fn select_rect_both(
    http: &mut PaintAppState,
    local: &mut PaintAppState,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) {
    assert_eq!(
        call_api(
            http,
            "POST",
            "/v1/selection/set",
            &json!({"x": x, "y": y, "width": width, "height": height})
        ),
        200
    );
    local.set_selection_rect(x, y, width, height).unwrap();
}

#[test]
fn http_open_records_same_telemetry_and_state_as_local_open() {
    let dir = unique_temp_dir("open-telemetry");
    let source_png = dir.join("source.png");
    let missing_png = dir.join("missing.png");
    fs::write(
        &source_png,
        Canvas::new(10, 6, Color::BLUE)
            .unwrap()
            .to_png_bytes()
            .unwrap(),
    )
    .unwrap();

    let (mut http, mut local) = paired_states(8, 8, Color::WHITE);
    http.startup_canvas_pending_limit_check = true;
    local.startup_canvas_pending_limit_check = true;

    let (http_status, http_open_events) = capture_test_events(|| {
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/open",
            &json!({"path": source_png.to_string_lossy()}),
        )
    });
    let ((), local_open_events) = capture_test_events(|| {
        local.modal = ActiveModal::OpenPath {
            path_text: source_png.display().to_string(),
            error: None,
        };
        local.confirm_open_path();
    });
    assert_eq!(http_status, 200);
    assert_eq!(http_open_events, vec![(Event::Open, true)]);
    assert_eq!(local_open_events, http_open_events);
    assert!(!http.canvas.is_dirty());
    assert!(!http.startup_canvas_pending_limit_check);
    assert_state_parity(&http, &local, "open valid");

    let before_missing = http.canvas.as_rgba().to_vec();
    let (missing_status, http_missing_events) = capture_test_events(|| {
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/open",
            &json!({"path": missing_png.to_string_lossy()}),
        )
    });
    let ((), local_missing_events) = capture_test_events(|| {
        local.modal = ActiveModal::OpenPath {
            path_text: missing_png.display().to_string(),
            error: None,
        };
        local.confirm_open_path();
    });
    assert_eq!(missing_status, 404);
    assert_eq!(http_missing_events, vec![(Event::Open, false)]);
    assert_eq!(local_missing_events, http_missing_events);
    assert_eq!(http.canvas.as_rgba(), before_missing.as_slice());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn http_save_records_same_telemetry_and_bytes_as_local_save() {
    let dir = unique_temp_dir("save-telemetry");
    let http_save = dir.join("http-saved.png");
    let local_save = dir.join("local-saved.png");
    let (mut http, mut local) = paired_states(8, 8, Color::WHITE);

    for state in [&mut http, &mut local] {
        state.set_tool(Tool::Pencil);
        state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
        state.end_stroke();
    }
    assert!(http.canvas.is_dirty());

    let (save_status, http_save_events) = capture_test_events(|| {
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/save",
            &json!({"path": http_save.to_string_lossy()}),
        )
    });
    let ((), local_save_events) = capture_test_events(|| {
        local.active_path = Some(local_save.clone());
        local.save();
    });
    assert_eq!(save_status, 200);
    assert_eq!(http_save_events, vec![(Event::Save, true)]);
    assert_eq!(local_save_events, http_save_events);
    assert!(!http.canvas.is_dirty());
    assert!(!local.canvas.is_dirty());
    assert_eq!(
        fs::read(&http_save).unwrap(),
        fs::read(&local_save).unwrap()
    );
    assert_eq!(http.active_path, Some(http_save));
    assert_eq!(local.active_path, Some(local_save));

    let unwritable = dir.join("no-such-dir").join("out.png");
    let (fail_status, http_fail_events) = capture_test_events(|| {
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/save",
            &json!({"path": unwritable.to_string_lossy()}),
        )
    });
    let ((), local_fail_events) = capture_test_events(|| {
        local.modal = ActiveModal::SaveAsPath {
            path_text: unwritable.display().to_string(),
            error: None,
        };
        local.confirm_save_as_path();
    });
    assert_eq!(fail_status, 422);
    assert_eq!(http_fail_events, vec![(Event::Save, false)]);
    assert_eq!(local_fail_events, http_fail_events);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn http_resize_and_clear_match_local_state_methods() {
    let (mut http, mut local) = paired_states(8, 6, Color::WHITE);
    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/resize",
            &json!({"width": 8, "height": 6})
        ),
        200
    );
    assert!(!local.resize_canvas(8, 6, ResizeMode::Crop, None).unwrap());
    assert_state_parity(&http, &local, "resize noop");

    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/resize",
            &json!({"width": 12, "height": 9, "mode": "crop", "fill": "#0000FFFF"})
        ),
        200
    );
    assert!(
        local
            .resize_canvas(12, 9, ResizeMode::Crop, Some(Color::BLUE))
            .unwrap()
    );
    assert_state_parity(&http, &local, "resize crop");

    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/resize",
            &json!({"width": 16, "height": 12, "mode": "stretch"})
        ),
        200
    );
    assert!(
        local
            .resize_canvas(16, 12, ResizeMode::Stretch, None)
            .unwrap()
    );
    assert_state_parity(&http, &local, "resize stretch");

    for state in [&mut http, &mut local] {
        seed_selection(state, 0, 0, 2, 2);
        state.lift_selection_if_stationary();
    }
    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/clear",
            &json!({"fill": "#FF0000FF"})
        ),
        200
    );
    local.clear_canvas_with_color(Color::RED);
    assert_state_parity(&http, &local, "clear explicit color");

    assert_eq!(
        call_api(&mut http, "POST", "/v1/canvas/clear", &json!({})),
        200
    );
    local.clear_canvas();
    assert_state_parity(&http, &local, "clear default");
}

#[test]
fn http_fill_shape_and_stroke_match_local_state_methods() {
    let (mut http, mut local) = paired_states(16, 12, Color::WHITE);
    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/draw/fill",
            &json!({"x": 99, "y": 99})
        ),
        422
    );
    assert_state_parity(&http, &local, "fill oob rejected");

    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/draw/fill",
            &json!({"x": 0, "y": 0, "color": "#00FF00FF"})
        ),
        200
    );
    local.set_tool(Tool::Fill);
    local.flood_fill_at(Point::new(0, 0), Color::GREEN);
    assert_eq!(http.canvas.get_pixel(0, 0), Some(Color::GREEN));
    assert_eq!(http.history.undo_len(), 1);
    assert_state_parity(&http, &local, "fill valid");

    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/draw/shape",
            &json!({
                "kind": "rect",
                "from": {"x": 1, "y": 1},
                "to": {"x": 5, "y": 4},
                "color": "#FF0000FF",
                "thickness": 1
            })
        ),
        200
    );
    local.set_tool(Tool::Rect);
    local.set_brush_size(1);
    local.commit_shape(ShapeParams::resolve(
        ShapeKind::Rect,
        Point::new(1, 1),
        Point::new(5, 4),
        1,
        FillMode::Outline,
        Some(Color::RED),
        None,
        local.primary_color,
        local.secondary_color,
    ));
    assert_state_parity(&http, &local, "draw shape");

    http.set_primary_color(Color::BLUE);
    local.set_primary_color(Color::BLUE);
    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/draw/stroke",
            &json!({
                "tool": "pencil",
                "size": 1,
                "tip": "round",
                "points": [{"x": 2, "y": 2}, {"x": 4, "y": 2}]
            })
        ),
        200
    );
    local.set_tool(Tool::Pencil);
    local.set_brush_size(1);
    local.set_brush_tip(BrushTip::Round);
    local.begin_stroke(Point::new(2, 2), PointerButton::Primary);
    local.continue_stroke(Point::new(4, 2));
    local.end_stroke();
    assert_state_parity(&http, &local, "draw stroke via GUI pointer");
}

#[test]
fn http_stroke_isolates_in_progress_same_tool_pointer_drag() {
    let mut state = PaintAppState::with_canvas(Canvas::new(12, 12, Color::WHITE).unwrap());
    state.set_tool(Tool::Pencil);
    state.set_primary_color(Color::RED);
    state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
    state.continue_stroke(Point::new(1, 0));
    assert_eq!(state.history.undo_len(), 1);
    assert!(state.drag.is_some());

    assert_eq!(
        call_api(
            &mut state,
            "POST",
            "/v1/draw/stroke",
            &json!({
                "tool": "pencil",
                "color": "#0000FFFF",
                "size": 1,
                "tip": "round",
                "points": [{"x": 4, "y": 4}, {"x": 5, "y": 4}]
            })
        ),
        200
    );
    assert_eq!(state.history.undo_len(), 2);
    assert!(state.drag.is_none());

    // Stale pointer continuation after the remote stroke must be a no-op.
    state.continue_stroke(Point::new(2, 0));
    assert_eq!(state.canvas.get_pixel(2, 0), Some(Color::WHITE));

    state.begin_stroke(Point::new(7, 7), PointerButton::Primary);
    state.end_stroke();
    assert_eq!(state.history.undo_len(), 3);

    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(7, 7), Some(Color::WHITE));
    assert_eq!(state.canvas.get_pixel(4, 4), Some(Color::BLUE));
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(4, 4), Some(Color::WHITE));
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));
    assert!(state.undo());
    assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::WHITE));
    assert_eq!(state.history.undo_len(), 0);
}

#[test]
fn http_marquee_selection_matches_gui_tool_and_telemetry() {
    let (mut http, mut local) = paired_states(12, 10, Color::WHITE);
    http.set_tool(Tool::Pencil);
    local.set_tool(Tool::Pencil);

    let (status, http_events) = capture_test_events(|| {
        call_api(
            &mut http,
            "POST",
            "/v1/selection/set",
            &json!({"x": 0, "y": 0, "width": 6, "height": 5}),
        )
    });
    let ((), local_events) = capture_test_events(|| {
        local.set_tool(Tool::Select);
        local.begin_stroke(Point::new(0, 0), PointerButton::Primary);
        local.continue_stroke(Point::new(5, 4));
        local.end_stroke();
    });
    assert_eq!(status, 200);
    assert_eq!(http_events, vec![(Event::Tool, true)]);
    assert_eq!(local_events, http_events);
    assert_eq!(http.status_message, "Tool: Select");
    assert_state_parity(&http, &local, "selection set from pencil matches GUI");
}

#[test]
fn http_text_and_eyedropper_match_local_state_methods() {
    let (mut http, mut local) = paired_states(16, 12, Color::WHITE);
    let text_style = TextStyle {
        color: Color::BLACK,
        font_size: font_size_for_scale(1),
        align: TextAlign::Left,
        outline_width: 0,
        outline_color: Color::BLACK,
    };
    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/draw/text",
            &json!({"x": 0, "y": 0, "text": "HI", "scale": 1, "color": "#000000FF"})
        ),
        200
    );
    local.set_tool(Tool::Text);
    local.set_font_size(font_size_for_scale(1));
    local.rasterize_text(Point::new(0, 0), "HI", text_style);
    assert_eq!(http.status_message, "Placed text");
    assert_eq!(http.history.undo_len(), 1);
    assert_state_parity(&http, &local, "draw text visible");

    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/draw/text",
            &json!({"x": 100, "y": 100, "text": "HI", "scale": 1})
        ),
        200
    );
    local.rasterize_text(Point::new(100, 100), "HI", text_style);
    assert_eq!(http.status_message, "No text placed");
    assert_eq!(http.history.undo_len(), 1);
    assert_state_parity(&http, &local, "draw text noop");

    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/draw/eyedropper",
            &json!({"x": 99, "y": 0})
        ),
        422
    );
    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/draw/eyedropper",
            &json!({"x": 2, "y": 2, "slot": "primary"})
        ),
        200
    );
    local.set_tool(Tool::Eyedropper);
    assert_eq!(
        local.pick_color_at(Point::new(2, 2), true),
        Some(http.primary_color)
    );
    assert_state_parity(&http, &local, "eyedropper primary");

    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/draw/eyedropper",
            &json!({"x": 1, "y": 1, "slot": "secondary"})
        ),
        200
    );
    assert_eq!(
        local.pick_color_at(Point::new(1, 1), false),
        Some(http.secondary_color)
    );
    assert_state_parity(&http, &local, "eyedropper secondary");
}

#[test]
fn http_place_and_selection_set_match_local_state_methods() {
    let dir = unique_temp_dir("place-selection");
    let place_png = dir.join("stamp.png");
    let missing_png = dir.join("missing.png");
    fs::write(
        &place_png,
        Canvas::new(3, 3, Color::GREEN)
            .unwrap()
            .to_png_bytes()
            .unwrap(),
    )
    .unwrap();

    let (mut http, mut local) = paired_states(12, 10, Color::WHITE);
    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/place",
            &json!({"path": missing_png.to_string_lossy()})
        ),
        404
    );
    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/place",
            &json!({"path": place_png.to_string_lossy(), "at": {"x": 1, "y": 1}, "commit": false})
        ),
        200
    );
    local
        .place_png_path(&place_png, Some(Point::new(1, 1)), false)
        .unwrap();
    assert_state_parity(&http, &local, "place floating");

    // selection/set while already in Tool::Select commits the existing floating layer.
    select_rect_both(&mut http, &mut local, 0, 0, 6, 5);
    assert_state_parity(&http, &local, "selection set commits floating");

    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/canvas/place",
            &json!({"path": place_png.to_string_lossy(), "at": {"x": 2, "y": 2}, "commit": true})
        ),
        200
    );
    local
        .place_png_path(&place_png, Some(Point::new(2, 2)), true)
        .unwrap();
    assert_state_parity(&http, &local, "place committed");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn http_crop_transform_and_history_match_local_state_methods() {
    let (mut http, mut local) = paired_states(12, 10, Color::WHITE);
    assert_eq!(
        call_api(&mut http, "POST", "/v1/selection/crop", &json!({})),
        422
    );
    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/transform",
            &json!({"operation": "flip_horizontal", "target": "selection"})
        ),
        422
    );
    select_rect_both(&mut http, &mut local, 0, 0, 6, 5);
    assert_eq!(
        call_api(&mut http, "POST", "/v1/selection/crop", &json!({})),
        200
    );
    local.crop_to_selection();
    assert_state_parity(&http, &local, "selection crop");

    assert_eq!(
        call_api(
            &mut http,
            "POST",
            "/v1/transform",
            &json!({"operation": "rotate_90_cw", "target": "canvas"})
        ),
        200
    );
    local.apply_canvas_transform(ImageTransform::Rotate90Cw);
    assert_state_parity(&http, &local, "transform canvas");

    assert_eq!(
        call_api(&mut http, "POST", "/v1/history/undo", &json!({"steps": 2})),
        200
    );
    assert!(local.undo_steps(2));
    assert_state_parity(&http, &local, "undo 2 steps");
    assert_eq!(
        call_api(&mut http, "POST", "/v1/history/redo", &json!({"steps": 2})),
        200
    );
    assert!(local.redo_steps(2));
    assert_state_parity(&http, &local, "redo 2 steps");

    let (mut empty_http, _) = paired_states(4, 4, Color::WHITE);
    seed_selection(&mut empty_http, 0, 0, 2, 2);
    assert_eq!(
        call_api(
            &mut empty_http,
            "POST",
            "/v1/history/undo",
            &json!({"steps": 1})
        ),
        422
    );
    assert!(empty_http.selection.is_some());
    assert_eq!(
        call_api(
            &mut empty_http,
            "POST",
            "/v1/history/redo",
            &json!({"steps": 1})
        ),
        422
    );
    assert!(empty_http.selection.is_some());
    assert!(!empty_http.undo_steps(0));
    assert!(!empty_http.redo_steps(0));
}

#[test]
fn empty_redo_preserves_floating_selection_and_single_point_stroke_matches_stamp() {
    let mut state = PaintAppState::with_canvas(Canvas::new(12, 12, Color::WHITE).unwrap());
    seed_selection(&mut state, 1, 1, 3, 3);
    state.lift_selection_if_stationary();
    let before_rgba = state.canvas.as_rgba().to_vec();
    let before_undo = state.history.undo_len();
    assert_eq!(
        call_api(&mut state, "POST", "/v1/history/redo", &json!({"steps": 1})),
        422
    );
    assert!(
        state
            .selection
            .as_ref()
            .and_then(|s| s.floating.as_ref())
            .is_some()
    );
    assert_eq!(state.canvas.as_rgba(), before_rgba.as_slice());
    assert_eq!(state.history.undo_len(), before_undo);

    for tip in [
        BrushTip::Round,
        BrushTip::Square,
        BrushTip::Pixel1px,
        BrushTip::Diamond,
        BrushTip::Dither,
    ] {
        let mut draw_state = PaintAppState::with_canvas(Canvas::new(12, 12, Color::WHITE).unwrap());
        draw_state.set_tool(Tool::Pencil);
        draw_state.set_brush_size(3);
        draw_state.set_brush_tip(tip);
        draw_state.set_primary_color(Color::RED);
        draw_state.begin_stroke(Point::new(5, 5), PointerButton::Primary);
        draw_state.end_stroke();

        let mut expected = Canvas::new(12, 12, Color::WHITE).unwrap();
        expected.draw_brush_stamp_styled(
            Point::new(5, 5),
            Color::RED,
            StrokeStyle::new(3, false).with_tip(tip),
        );
        assert_eq!(draw_state.canvas.as_rgba(), expected.as_rgba(), "{tip:?}");
        assert_eq!(draw_state.history.undo_len(), 1, "{tip:?}");
    }
}
