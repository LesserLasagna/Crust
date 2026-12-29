//! `OpenAPI` 3.1 route dispatch and `PaintAppState` command execution.

use std::io::ErrorKind;
use std::path::PathBuf;

use crust_core::{Canvas, Color, ImageTransform, IoError, Point, SelectionRect, StrokeStyle, Tool};
use serde_json::{Value, json};

use super::http::{ApiError, HttpResponse};
use super::schema::{
    self, ApiCommand, EyedropperSlot, FillMode, ResizeMode, ShapeKind, StrokeKind, TransformTarget,
    ZoomAction, ZoomStep,
};
use crate::state::{ActiveModal, ActiveSelection, PaintAppState};
use crate::updates::{AppMetadata, UpdateCheckState, running_version};

/// Embedded `OpenAPI` 3.1 specification served on `GET /openapi.yaml`.
pub(super) const OPENAPI_YAML: &str = include_str!("../../../../openapi/crust-api.yaml");

/// Complete list of `(METHOD, PATH)` pairs specified by `openapi/crust-api.yaml`.
#[cfg(test)]
pub(super) const OPENAPI_ROUTES: &[(&str, &str)] = &[
    ("GET", "/openapi.yaml"),
    ("GET", "/v1/health"),
    ("GET", "/v1/meta"),
    ("GET", "/v1/updates/check"),
    ("GET", "/v1/state"),
    ("GET", "/v1/canvas/png"),
    ("POST", "/v1/canvas/new"),
    ("POST", "/v1/canvas/open"),
    ("POST", "/v1/canvas/place"),
    ("POST", "/v1/canvas/save"),
    ("POST", "/v1/canvas/resize"),
    ("POST", "/v1/canvas/clear"),
    ("POST", "/v1/draw/stroke"),
    ("POST", "/v1/draw/shape"),
    ("POST", "/v1/draw/fill"),
    ("POST", "/v1/draw/text"),
    ("POST", "/v1/draw/eyedropper"),
    ("POST", "/v1/selection/set"),
    ("POST", "/v1/selection/move"),
    ("POST", "/v1/selection/commit"),
    ("POST", "/v1/selection/cancel"),
    ("POST", "/v1/selection/cut"),
    ("POST", "/v1/selection/copy"),
    ("POST", "/v1/selection/paste"),
    ("POST", "/v1/selection/resize"),
    ("POST", "/v1/selection/delete"),
    ("POST", "/v1/selection/crop"),
    ("POST", "/v1/transform"),
    ("POST", "/v1/history/undo"),
    ("POST", "/v1/history/redo"),
    ("POST", "/v1/view/zoom"),
];

pub(super) fn parse_route(method: &str, path: &str, body: &[u8]) -> Result<ApiCommand, ApiError> {
    match (method, path) {
        ("GET", "/v1/health") => Ok(ApiCommand::Health),
        ("GET", "/v1/meta") => Ok(ApiCommand::Meta),
        ("GET", "/v1/state") => Ok(ApiCommand::GetState),
        ("GET", "/v1/canvas/png") => Ok(ApiCommand::GetCanvasPng),
        ("POST", "/v1/canvas/new") => schema::parse_canvas_new(body),
        ("POST", "/v1/canvas/open") => schema::parse_canvas_open(body),
        ("POST", "/v1/canvas/place") => schema::parse_canvas_place(body),
        ("POST", "/v1/canvas/save") => schema::parse_canvas_save(body),
        ("POST", "/v1/canvas/resize") => schema::parse_canvas_resize(body),
        ("POST", "/v1/canvas/clear") => schema::parse_canvas_clear(body),
        ("POST", "/v1/draw/stroke") => schema::parse_draw_stroke(body),
        ("POST", "/v1/draw/shape") => schema::parse_draw_shape(body),
        ("POST", "/v1/draw/fill") => schema::parse_draw_fill(body),
        ("POST", "/v1/draw/text") => schema::parse_draw_text(body),
        ("POST", "/v1/draw/eyedropper") => schema::parse_draw_eyedropper(body),
        ("POST", "/v1/selection/set") => schema::parse_selection_set(body),
        ("POST", "/v1/selection/move") => schema::parse_selection_move(body),
        ("POST", "/v1/selection/commit") => {
            schema::reject_unknown_fields(&schema::parse_optional_object(body)?, &[])?;
            Ok(ApiCommand::SelectionCommit)
        }
        ("POST", "/v1/selection/cancel") => {
            schema::reject_unknown_fields(&schema::parse_optional_object(body)?, &[])?;
            Ok(ApiCommand::SelectionCancel)
        }
        ("POST", "/v1/selection/cut") => {
            schema::reject_unknown_fields(&schema::parse_optional_object(body)?, &[])?;
            Ok(ApiCommand::SelectionCut)
        }
        ("POST", "/v1/selection/copy") => {
            schema::reject_unknown_fields(&schema::parse_optional_object(body)?, &[])?;
            Ok(ApiCommand::SelectionCopy)
        }
        ("POST", "/v1/selection/paste") => schema::parse_selection_paste(body),
        ("POST", "/v1/selection/resize") => schema::parse_selection_resize(body),
        ("POST", "/v1/selection/delete") => {
            schema::reject_unknown_fields(&schema::parse_optional_object(body)?, &[])?;
            Ok(ApiCommand::SelectionDelete)
        }
        ("POST", "/v1/selection/crop") => {
            schema::reject_unknown_fields(&schema::parse_optional_object(body)?, &[])?;
            Ok(ApiCommand::SelectionCrop)
        }
        ("POST", "/v1/transform") => schema::parse_transform(body),
        ("POST", "/v1/history/undo") => Ok(ApiCommand::HistoryUndo {
            steps: schema::parse_history_steps(body)?,
        }),
        ("POST", "/v1/history/redo") => Ok(ApiCommand::HistoryRedo {
            steps: schema::parse_history_steps(body)?,
        }),
        ("POST", "/v1/view/zoom") => schema::parse_view_zoom(body),
        (
            _,
            "/openapi.yaml" | "/v1/health" | "/v1/meta" | "/v1/updates/check" | "/v1/state"
            | "/v1/canvas/png",
        ) => Err(ApiError::method_not_allowed("GET")),
        (
            _,
            "/v1/canvas/new"
            | "/v1/canvas/open"
            | "/v1/canvas/place"
            | "/v1/canvas/save"
            | "/v1/canvas/resize"
            | "/v1/canvas/clear"
            | "/v1/draw/stroke"
            | "/v1/draw/shape"
            | "/v1/draw/fill"
            | "/v1/draw/text"
            | "/v1/draw/eyedropper"
            | "/v1/selection/set"
            | "/v1/selection/move"
            | "/v1/selection/commit"
            | "/v1/selection/cancel"
            | "/v1/selection/cut"
            | "/v1/selection/copy"
            | "/v1/selection/paste"
            | "/v1/selection/resize"
            | "/v1/selection/delete"
            | "/v1/selection/crop"
            | "/v1/transform"
            | "/v1/history/undo"
            | "/v1/history/redo"
            | "/v1/view/zoom",
        ) => Err(ApiError::method_not_allowed("POST")),
        _ => Err(ApiError::not_found(
            "route_not_found",
            format!("Unknown route: {method} {path}"),
        )),
    }
}

pub(super) fn format_rgba_hex(color: Color) -> String {
    color.to_hex_rgba()
}

const fn tool_name(tool: Tool) -> &'static str {
    match tool {
        Tool::Pencil => "pencil",
        Tool::Eraser => "eraser",
        Tool::Fill => "fill",
        Tool::Line => "line",
        Tool::Rect => "rect",
        Tool::Ellipse => "ellipse",
        Tool::Eyedropper => "eyedropper",
        Tool::Select => "select",
        Tool::Text => "text",
    }
}

pub(super) fn state_to_json(state: &PaintAppState) -> Value {
    let selection = state.selection.as_ref().map(|active| {
        let (x, y, width, height) = active.floating.as_ref().map_or_else(
            || {
                (
                    i64::from(active.bounds.x),
                    i64::from(active.bounds.y),
                    active.bounds.width,
                    active.bounds.height,
                )
            },
            |floating| {
                (
                    i64::from(floating.offset.x),
                    i64::from(floating.offset.y),
                    floating.patch.width(),
                    floating.patch.height(),
                )
            },
        );
        json!({
            "x": x,
            "y": y,
            "width": width,
            "height": height,
        })
    });

    json!({
        "width": state.canvas.width(),
        "height": state.canvas.height(),
        "dirty": state.canvas.is_dirty(),
        "file_path": state.active_path.as_ref().map(|p| p.display().to_string()),
        "zoom": f64::from(state.zoom),
        "primary_color": format_rgba_hex(state.primary_color),
        "secondary_color": format_rgba_hex(state.secondary_color),
        "active_tool": tool_name(state.tool),
        "brush_tip": state.brush_tip().as_str(),
        "undo_depth": state.history.undo_len(),
        "redo_depth": state.history.redo_len(),
        "can_undo": state.history.can_undo(),
        "can_redo": state.history.can_redo(),
        "selection": selection,
    })
}

fn mutation_ok(state: &PaintAppState, message: impl Into<String>) -> HttpResponse {
    let msg: String = message.into();
    HttpResponse::ok_json(&json!({
        "ok": true,
        "message": msg,
        "state": state_to_json(state),
    }))
}

pub(super) fn update_check_to_response(outcome: UpdateCheckState) -> HttpResponse {
    match outcome {
        UpdateCheckState::UpToDate {
            current,
            latest,
            release_url,
        } => HttpResponse::ok_json(&json!({
            "current_version": current,
            "latest_version": latest,
            "update_available": false,
            "release_url": release_url,
        })),
        UpdateCheckState::UpdateAvailable {
            current,
            latest,
            release_name,
            release_url,
            notes_excerpt,
            ..
        } => {
            let mut obj = json!({
                "current_version": current,
                "latest_version": latest,
                "update_available": true,
                "release_name": release_name,
                "release_url": release_url,
            });
            if let (Some(notes), Some(map)) = (notes_excerpt, obj.as_object_mut()) {
                map.insert("notes_excerpt".to_owned(), Value::String(notes));
            }
            HttpResponse::ok_json(&obj)
        }
        UpdateCheckState::Error(msg) => {
            ApiError::service_unavailable("update_check_failed", msg).into_response()
        }
        UpdateCheckState::Idle | UpdateCheckState::WebManaged => ApiError::service_unavailable(
            "update_check_unavailable",
            "Update check did not produce a desktop result",
        )
        .into_response(),
    }
}

pub(super) fn execute_command(state: &mut PaintAppState, cmd: ApiCommand) -> HttpResponse {
    match execute_command_inner(state, cmd) {
        Ok(resp) => resp,
        Err(err) => err.into_response(),
    }
}

fn execute_command_inner(
    state: &mut PaintAppState,
    cmd: ApiCommand,
) -> Result<HttpResponse, ApiError> {
    match cmd {
        ApiCommand::Health => Ok(HttpResponse::ok_json(&json!({
            "ok": true,
            "pid": std::process::id(),
            "version": running_version(),
        }))),
        ApiCommand::Meta => {
            let meta = AppMetadata::current();
            Ok(HttpResponse::ok_json(&json!({
                "version": meta.version,
                "license": meta.license,
                "target": meta.target,
                "repository_url": meta.repository_url,
                "releases_url": meta.releases_url,
                "wiki_url": meta.wiki_url,
            })))
        }
        ApiCommand::GetState => Ok(HttpResponse::ok_json(&state_to_json(state))),
        ApiCommand::GetCanvasPng => {
            let png = state.canvas.to_png_bytes().map_err(|err| {
                ApiError::service_unavailable("png_encode_failed", err.to_string())
            })?;
            Ok(HttpResponse::ok_png(png))
        }
        ApiCommand::CanvasNew {
            width,
            height,
            fill,
        } => exec_canvas_new(state, width, height, fill),
        ApiCommand::CanvasOpen { path } => exec_canvas_open(state, &path),
        ApiCommand::CanvasPlace { path, at, commit } => exec_canvas_place(state, &path, at, commit),
        ApiCommand::CanvasSave { path } => exec_canvas_save(state, path),
        ApiCommand::CanvasResize {
            width,
            height,
            mode,
            fill,
        } => exec_canvas_resize(state, width, height, mode, fill),
        ApiCommand::CanvasClear { fill } => Ok(exec_canvas_clear(state, fill)),
        ApiCommand::DrawStroke { .. }
        | ApiCommand::DrawShape { .. }
        | ApiCommand::DrawFill { .. }
        | ApiCommand::DrawText { .. }
        | ApiCommand::DrawEyedropper { .. } => exec_draw_command(state, cmd),
        ApiCommand::SelectionSet { .. }
        | ApiCommand::SelectionMove { .. }
        | ApiCommand::SelectionCommit
        | ApiCommand::SelectionCancel
        | ApiCommand::SelectionCut
        | ApiCommand::SelectionCopy
        | ApiCommand::SelectionPaste { .. }
        | ApiCommand::SelectionResize { .. }
        | ApiCommand::SelectionDelete
        | ApiCommand::SelectionCrop => exec_selection_command(state, &cmd),
        ApiCommand::Transform { operation, target } => exec_transform(state, operation, target),
        ApiCommand::HistoryUndo { steps } => exec_undo(state, steps),
        ApiCommand::HistoryRedo { steps } => exec_redo(state, steps),
        ApiCommand::ViewZoom { action } => {
            match action {
                ZoomAction::Factor(factor) => state.set_zoom(factor),
                ZoomAction::Step(ZoomStep::In) => state.zoom_in(),
                ZoomAction::Step(ZoomStep::Out) => state.zoom_out(),
                ZoomAction::Step(ZoomStep::Reset) => state.reset_zoom(),
            }
            Ok(HttpResponse::ok_json(&state_to_json(state)))
        }
    }
}

fn exec_draw_command(state: &mut PaintAppState, cmd: ApiCommand) -> Result<HttpResponse, ApiError> {
    match cmd {
        ApiCommand::DrawStroke {
            tool,
            color,
            size,
            tip,
            points,
        } => Ok(exec_draw_stroke(state, tool, color, size, tip, &points)),
        ApiCommand::DrawShape {
            kind,
            from,
            to,
            color,
            fill_mode,
            fill_color,
            thickness,
        } => Ok(exec_draw_shape(
            state, kind, from, to, color, fill_mode, fill_color, thickness,
        )),
        ApiCommand::DrawFill { x, y, color } => exec_draw_fill(state, x, y, color),
        ApiCommand::DrawText {
            x,
            y,
            text,
            scale,
            color,
            align,
            outline_width,
            outline_color,
        } => Ok(exec_draw_text(
            state,
            x,
            y,
            &text,
            scale,
            color,
            align,
            outline_width,
            outline_color,
        )),
        ApiCommand::DrawEyedropper { x, y, slot } => exec_eyedropper(state, x, y, slot),
        _ => Err(ApiError::bad_request(
            "invalid_command",
            "Unsupported draw command",
        )),
    }
}

fn exec_selection_command(
    state: &mut PaintAppState,
    cmd: &ApiCommand,
) -> Result<HttpResponse, ApiError> {
    match *cmd {
        ApiCommand::SelectionSet {
            x,
            y,
            width,
            height,
        } => exec_selection_set(state, x, y, width, height),
        ApiCommand::SelectionMove { dx, dy } => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.move_active_selection_by(dx, dy);
            Ok(mutation_ok(state, "Moved selection"))
        }
        ApiCommand::SelectionCommit => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.commit_floating_selection();
            Ok(mutation_ok(state, "Committed selection"))
        }
        ApiCommand::SelectionCancel => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.cancel_selection_or_drag();
            Ok(mutation_ok(state, "Canceled selection"))
        }
        ApiCommand::SelectionCut => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.cut_selection();
            Ok(mutation_ok(state, state.status_message.clone()))
        }
        ApiCommand::SelectionCopy => {
            state.copy_selection();
            Ok(mutation_ok(state, state.status_message.clone()))
        }
        ApiCommand::SelectionPaste {
            at,
            width,
            height,
            alpha,
        } => {
            let target_size = width.zip(height);
            state
                .paste_selection_with_options(at, target_size, alpha)
                .map_err(|msg| ApiError::unprocessable("paste_failed", msg))?;
            Ok(mutation_ok(state, state.status_message.clone()))
        }
        ApiCommand::SelectionResize { width, height } => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state
                .resize_active_selection(width, height)
                .map_err(|msg| ApiError::unprocessable("resize_failed", msg))?;
            Ok(mutation_ok(state, state.status_message.clone()))
        }
        ApiCommand::SelectionDelete => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.delete_selection();
            Ok(mutation_ok(state, state.status_message.clone()))
        }
        ApiCommand::SelectionCrop => exec_selection_crop(state),
        _ => Err(ApiError::bad_request(
            "invalid_command",
            "Unsupported selection command",
        )),
    }
}

fn exec_selection_crop(state: &mut PaintAppState) -> Result<HttpResponse, ApiError> {
    let Some((sx, sy, sw, sh)) = state.selection_outline_rect() else {
        return Err(ApiError::unprocessable(
            "no_selection",
            "No active selection",
        ));
    };
    let ex = i32::try_from(sx.saturating_add(i64::from(sw)).saturating_sub(1)).unwrap_or(i32::MAX);
    let ey = i32::try_from(sy.saturating_add(i64::from(sh)).saturating_sub(1)).unwrap_or(i32::MAX);
    let intersects = SelectionRect::from_points_clamped(
        Point::new(
            i32::try_from(sx).unwrap_or(i32::MIN),
            i32::try_from(sy).unwrap_or(i32::MIN),
        ),
        Point::new(ex, ey),
        state.canvas.width(),
        state.canvas.height(),
    )
    .is_some();
    if !intersects {
        return Err(ApiError::unprocessable(
            "out_of_bounds",
            "Active selection does not intersect the canvas",
        ));
    }
    state.crop_to_selection();
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_canvas_new(
    state: &mut PaintAppState,
    width: u32,
    height: u32,
    fill: Option<Color>,
) -> Result<HttpResponse, ApiError> {
    let canvas = Canvas::new(width, height, fill.unwrap_or(Color::WHITE))
        .map_err(|err| ApiError::unprocessable("invalid_dimensions", err.to_string()))?;
    state.canvas = canvas;
    state.document_generation = state.document_generation.wrapping_add(1);
    state.startup_canvas_pending_limit_check = false;
    state.history.clear();
    state.active_path = None;
    state.drag = None;
    state.selection = None;
    state.text_entry = None;
    state.modal = ActiveModal::None;
    state.texture_dirty = true;
    state.status_message = format!("Created {width}x{height} canvas");
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_canvas_open(state: &mut PaintAppState, path: &str) -> Result<HttpResponse, ApiError> {
    let loaded = match Canvas::load_png(path) {
        Ok(canvas) => canvas,
        Err(IoError::Io(err)) if err.kind() == ErrorKind::NotFound => {
            return Err(ApiError::not_found(
                "file_not_found",
                format!("PNG file not found: {path}"),
            ));
        }
        Err(err) => return Err(ApiError::unprocessable("open_failed", err.to_string())),
    };
    let w = loaded.width();
    let h = loaded.height();
    state.canvas = loaded;
    state.document_generation = state.document_generation.wrapping_add(1);
    state.startup_canvas_pending_limit_check = false;
    state.history.clear();
    state.active_path = Some(PathBuf::from(path));
    state.drag = None;
    state.selection = None;
    state.text_entry = None;
    state.modal = ActiveModal::None;
    state.texture_dirty = true;
    state.status_message = format!("Opened {path} ({w}x{h})");
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_canvas_place(
    state: &mut PaintAppState,
    path: &str,
    at: Option<Point>,
    commit: bool,
) -> Result<HttpResponse, ApiError> {
    let loaded = match Canvas::load_png(path) {
        Ok(canvas) => canvas,
        Err(IoError::Io(err)) if err.kind() == ErrorKind::NotFound => {
            return Err(ApiError::not_found(
                "file_not_found",
                format!("PNG file not found: {path}"),
            ));
        }
        Err(IoError::Io(err))
            if err.kind() == ErrorKind::InvalidData
                && err.to_string().contains("maximum supported size") =>
        {
            return Err(ApiError::payload_too_large(err.to_string()));
        }
        Err(err) => return Err(ApiError::unprocessable("place_failed", err.to_string())),
    };
    let w = loaded.width();
    let h = loaded.height();
    state
        .place_imported_canvas(&loaded, at)
        .map_err(|msg| ApiError::unprocessable("place_failed", msg))?;
    if commit {
        state.commit_floating_selection();
        state.status_message = format!("Placed and committed {path} ({w}x{h})");
    }
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_canvas_save(
    state: &mut PaintAppState,
    path: Option<String>,
) -> Result<HttpResponse, ApiError> {
    let target = path
        .map(PathBuf::from)
        .or_else(|| state.active_path.clone())
        .ok_or_else(|| {
            ApiError::unprocessable(
                "missing_path",
                "Canvas has no active path; provide 'path' to save",
            )
        })?;
    state.confirm_text_entry();
    state.commit_floating_selection();
    state
        .canvas
        .save_png(&target)
        .map_err(|err| ApiError::unprocessable("save_failed", err.to_string()))?;
    state.canvas.mark_clean();
    state.active_path = Some(target.clone());
    state.status_message = format!("Saved {}", target.display());
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_canvas_resize(
    state: &mut PaintAppState,
    width: u32,
    height: u32,
    mode: ResizeMode,
    fill: Option<Color>,
) -> Result<HttpResponse, ApiError> {
    if width == state.canvas.width() && height == state.canvas.height() {
        return Ok(mutation_ok(state, "Canvas already at requested size"));
    }
    Canvas::validate_dimensions(width, height)
        .map_err(|err| ApiError::unprocessable("resize_failed", err.to_string()))?;
    state.confirm_text_entry();
    state.cancel_stroke();
    state.commit_floating_selection();
    state.selection = None;
    let before = state.canvas.clone();
    match mode {
        ResizeMode::Crop => {
            state
                .canvas
                .resize(width, height, fill.unwrap_or(state.secondary_color))
                .map_err(|err| ApiError::unprocessable("resize_failed", err.to_string()))?;
        }
        ResizeMode::Stretch => {
            state
                .canvas
                .resize_stretch(width, height)
                .map_err(|err| ApiError::unprocessable("resize_failed", err.to_string()))?;
        }
    }
    state.history.push_labeled(&before, "Resize Canvas");
    state.texture_dirty = true;
    state.status_message = format!("Resized canvas to {width}x{height}");
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_canvas_clear(state: &mut PaintAppState, fill: Option<Color>) -> HttpResponse {
    if let Some(color) = fill {
        state.cancel_stroke();
        if let Some(origin) = state
            .selection
            .take()
            .and_then(|s| s.floating)
            .and_then(|f| f.origin_snapshot)
        {
            state.canvas = origin;
        }
        state.history.push_labeled(&state.canvas, "Clear Canvas");
        state.canvas.clear(color);
        state.texture_dirty = true;
        "Cleared canvas".clone_into(&mut state.status_message);
    } else {
        state.clear_canvas();
    }
    mutation_ok(state, state.status_message.clone())
}

fn exec_draw_stroke(
    state: &mut PaintAppState,
    tool: StrokeKind,
    color: Option<Color>,
    size: u16,
    tip: crust_core::BrushTip,
    points: &[Point],
) -> HttpResponse {
    let target_tool = match tool {
        StrokeKind::Pencil => Tool::Pencil,
        StrokeKind::Eraser => Tool::Eraser,
    };
    state.set_tool(target_tool);
    state.set_brush_size(size);
    state.set_brush_tip(tip);
    let draw_color = color.unwrap_or(match tool {
        StrokeKind::Pencil => state.primary_color,
        StrokeKind::Eraser => state.secondary_color,
    });
    let style = StrokeStyle::new(size, false).with_tip(tip);
    // Like a pointer stroke, one that cannot touch the canvas records no history.
    let reaches = points.first().is_some_and(|&first| {
        std::iter::once(first)
            .chain(points.iter().copied())
            .zip(points.iter().copied())
            .any(|(from, to)| crate::state::stroke_reaches_canvas(&state.canvas, style, from, to))
    });
    if reaches {
        state
            .history
            .push_labeled(&state.canvas, crate::state::tool_label(target_tool));
    }
    if let Some(&first) = points.first() {
        state
            .canvas
            .draw_brush_stamp_styled(first, draw_color, style);
        let mut prev = first;
        for &next in points.iter().skip(1) {
            state.canvas.draw_line(prev, next, draw_color, style);
            prev = next;
        }
    }
    state.texture_dirty = true;
    mutation_ok(state, "Applied stroke")
}

#[expect(
    clippy::too_many_arguments,
    reason = "maps DrawShapeRequest fields directly without extra wrapper boilerplate"
)]
fn exec_draw_shape(
    state: &mut PaintAppState,
    kind: ShapeKind,
    from: Point,
    to: Point,
    color: Option<Color>,
    fill_mode: FillMode,
    fill_color: Option<Color>,
    thickness: u16,
) -> HttpResponse {
    let target_tool = match kind {
        ShapeKind::Line => Tool::Line,
        ShapeKind::Rect => Tool::Rect,
        ShapeKind::Ellipse => Tool::Ellipse,
    };
    state.set_tool(target_tool);
    state.set_brush_size(thickness);
    let outline_color = color.unwrap_or(state.primary_color);
    let interior_color = fill_color.unwrap_or(match fill_mode {
        FillMode::Both => state.secondary_color,
        FillMode::Outline | FillMode::Filled => outline_color,
    });
    state
        .history
        .push_labeled(&state.canvas, crate::state::tool_label(target_tool));
    match kind {
        ShapeKind::Line => {
            state
                .canvas
                .draw_line(from, to, outline_color, StrokeStyle::new(thickness, false));
        }
        ShapeKind::Rect => draw_shape_variants(
            fill_mode,
            thickness,
            outline_color,
            interior_color,
            |c, style| state.canvas.draw_rect(from, to, c, style),
        ),
        ShapeKind::Ellipse => draw_shape_variants(
            fill_mode,
            thickness,
            outline_color,
            interior_color,
            |c, style| state.canvas.draw_ellipse(from, to, c, style),
        ),
    }
    state.texture_dirty = true;
    mutation_ok(state, "Applied shape")
}

fn draw_shape_variants(
    fill_mode: FillMode,
    thickness: u16,
    outline_color: Color,
    interior_color: Color,
    mut draw: impl FnMut(Color, StrokeStyle),
) {
    match fill_mode {
        FillMode::Outline => draw(outline_color, StrokeStyle::new(thickness, false)),
        FillMode::Filled => draw(interior_color, StrokeStyle::new(thickness, true)),
        FillMode::Both => {
            draw(interior_color, StrokeStyle::new(thickness, true));
            draw(outline_color, StrokeStyle::new(thickness, false));
        }
    }
}

fn exec_draw_fill(
    state: &mut PaintAppState,
    x: i32,
    y: i32,
    color: Option<Color>,
) -> Result<HttpResponse, ApiError> {
    if !state.canvas.in_bounds(x, y) {
        return Err(ApiError::unprocessable(
            "out_of_bounds",
            format!("Fill point ({x}, {y}) is outside canvas bounds"),
        ));
    }
    state.set_tool(Tool::Fill);
    let fill_color = color.unwrap_or(state.primary_color);
    let pt = Point::new(x, y);
    if state
        .canvas
        .get_pixel(x, y)
        .is_some_and(|c| c != fill_color)
    {
        state.history.push_labeled(&state.canvas, "Fill");
        let _ = state.canvas.flood_fill(pt, fill_color);
        state.texture_dirty = true;
    }
    Ok(mutation_ok(state, "Applied flood fill"))
}

#[expect(
    clippy::too_many_arguments,
    reason = "API handler forwards all DrawTextRequest parameters cleanly"
)]
fn exec_draw_text(
    state: &mut PaintAppState,
    x: i32,
    y: i32,
    text: &str,
    scale: u32,
    color: Option<Color>,
    align: crust_core::TextAlign,
    outline_width: u32,
    outline_color: Option<Color>,
) -> HttpResponse {
    state.set_tool(Tool::Text);
    state.set_font_size(scale.saturating_mul(8));
    let style = crust_core::TextStyle {
        color: color.unwrap_or(state.primary_color),
        font_size: state.font_size,
        align,
        outline_width,
        outline_color: outline_color.unwrap_or(Color::BLACK),
    };
    let mut next = state.canvas.clone();
    if next.draw_text_styled(Point::new(x, y), text, style)
        && next.as_rgba() != state.canvas.as_rgba()
    {
        state.history.push_labeled(&state.canvas, "Text");
        state.canvas = next;
        state.texture_dirty = true;
        "Placed text".clone_into(&mut state.status_message);
    } else {
        "No text placed".clone_into(&mut state.status_message);
    }
    mutation_ok(state, state.status_message.clone())
}

fn exec_eyedropper(
    state: &mut PaintAppState,
    x: i32,
    y: i32,
    slot: EyedropperSlot,
) -> Result<HttpResponse, ApiError> {
    let picked = state.canvas.pick_color(Point::new(x, y)).ok_or_else(|| {
        ApiError::unprocessable(
            "out_of_bounds",
            format!("Eyedropper point ({x}, {y}) is outside canvas bounds"),
        )
    })?;
    state.set_tool(Tool::Eyedropper);
    let slot_str = match slot {
        EyedropperSlot::Primary => {
            state.set_primary_color(picked);
            "primary"
        }
        EyedropperSlot::Secondary => {
            state.set_secondary_color(picked);
            "secondary"
        }
    };
    Ok(HttpResponse::ok_json(&json!({
        "ok": true,
        "color": format_rgba_hex(picked),
        "slot": slot_str,
        "state": state_to_json(state),
    })))
}

fn exec_selection_set(
    state: &mut PaintAppState,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<HttpResponse, ApiError> {
    let w_i64 = i64::from(width);
    let h_i64 = i64::from(height);
    let end_x =
        i32::try_from(i64::from(x).saturating_add(w_i64).saturating_sub(1)).unwrap_or(i32::MAX);
    let end_y =
        i32::try_from(i64::from(y).saturating_add(h_i64).saturating_sub(1)).unwrap_or(i32::MAX);
    let bounds = SelectionRect::from_points_clamped(
        Point::new(x, y),
        Point::new(end_x, end_y),
        state.canvas.width(),
        state.canvas.height(),
    )
    .ok_or_else(|| {
        ApiError::unprocessable(
            "out_of_bounds",
            "Selection rectangle does not intersect the canvas",
        )
    })?;

    state.confirm_text_entry();
    state.cancel_stroke();
    state.commit_floating_selection();
    state.tool = Tool::Select;
    state.selection = Some(ActiveSelection {
        bounds,
        floating: None,
    });
    state.texture_dirty = true;
    Ok(mutation_ok(state, "Set selection"))
}

fn exec_transform(
    state: &mut PaintAppState,
    operation: ImageTransform,
    target: TransformTarget,
) -> Result<HttpResponse, ApiError> {
    match target {
        TransformTarget::Auto => state.apply_transform(operation),
        TransformTarget::Selection => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.apply_transform(operation);
        }
        TransformTarget::Canvas => {
            state.confirm_text_entry();
            state.commit_floating_selection();
            state.selection = None;
            state.apply_transform(operation);
        }
    }
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_undo(state: &mut PaintAppState, steps: usize) -> Result<HttpResponse, ApiError> {
    if !state.history.can_undo() {
        return Err(ApiError::unprocessable(
            "nothing_to_undo",
            "Nothing on the undo stack",
        ));
    }
    for _ in 0..steps {
        if !state.undo() {
            break;
        }
    }
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_redo(state: &mut PaintAppState, steps: usize) -> Result<HttpResponse, ApiError> {
    if !state.history.can_redo() {
        return Err(ApiError::unprocessable(
            "nothing_to_redo",
            "Nothing on the redo stack",
        ));
    }
    for _ in 0..steps {
        if !state.redo() {
            break;
        }
    }
    Ok(mutation_ok(state, state.status_message.clone()))
}
