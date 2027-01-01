//! `OpenAPI` 3.1 route dispatch and `PaintAppState` command execution.

use std::io::ErrorKind;
use std::path::PathBuf;

use crust_core::{Color, FillMode, ImageTransform, IoError, Point, ShapeKind, StrokeTool, Tool};
use serde_json::{Value, json};

use super::http::{ApiError, HttpResponse};
use super::schema::{
    self, ApiCommand, EyedropperSlot, ResizeMode, TransformTarget, ZoomAction, ZoomStep,
};
use crate::state::{
    CropSelectionError, PaintAppState, PlaceImageError, ShapeDrawParams, TextDrawParams,
};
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
    state.try_crop_to_selection().map_err(|err| match err {
        CropSelectionError::NoSelection => {
            ApiError::unprocessable("no_selection", "No active selection")
        }
        CropSelectionError::OutOfBounds => ApiError::unprocessable(
            "out_of_bounds",
            "Active selection does not intersect the canvas",
        ),
    })?;
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_canvas_new(
    state: &mut PaintAppState,
    width: u32,
    height: u32,
    fill: Option<Color>,
) -> Result<HttpResponse, ApiError> {
    state
        .new_canvas(width, height, fill.unwrap_or(Color::WHITE))
        .map_err(|err| ApiError::unprocessable("invalid_dimensions", err.to_string()))?;
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_canvas_open(state: &mut PaintAppState, path: &str) -> Result<HttpResponse, ApiError> {
    match state.open_png_path(path) {
        Ok(()) => Ok(mutation_ok(state, state.status_message.clone())),
        Err(IoError::Io(err)) if err.kind() == ErrorKind::NotFound => Err(ApiError::not_found(
            "file_not_found",
            format!("PNG file not found: {path}"),
        )),
        Err(err) => Err(ApiError::unprocessable("open_failed", err.to_string())),
    }
}

fn exec_canvas_place(
    state: &mut PaintAppState,
    path: &str,
    at: Option<Point>,
    commit: bool,
) -> Result<HttpResponse, ApiError> {
    match state.place_png_path(path, at, commit) {
        Ok(()) => Ok(mutation_ok(state, state.status_message.clone())),
        Err(PlaceImageError::Io(IoError::Io(err))) if err.kind() == ErrorKind::NotFound => Err(
            ApiError::not_found("file_not_found", format!("PNG file not found: {path}")),
        ),
        Err(PlaceImageError::Io(IoError::Io(err)))
            if err.kind() == ErrorKind::InvalidData
                && err.to_string().contains("maximum supported size") =>
        {
            Err(ApiError::payload_too_large(err.to_string()))
        }
        Err(err) => Err(ApiError::unprocessable("place_failed", err.to_string())),
    }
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
    state
        .save_png_to_path(&target)
        .map_err(|err| ApiError::unprocessable("save_failed", err.to_string()))?;
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_canvas_resize(
    state: &mut PaintAppState,
    width: u32,
    height: u32,
    mode: ResizeMode,
    fill: Option<Color>,
) -> Result<HttpResponse, ApiError> {
    let resized = state
        .resize_canvas(width, height, mode, fill)
        .map_err(|err| ApiError::unprocessable("resize_failed", err.to_string()))?;
    let message = if resized {
        state.status_message.clone()
    } else {
        "Canvas already at requested size".to_owned()
    };
    Ok(mutation_ok(state, message))
}

fn exec_canvas_clear(state: &mut PaintAppState, fill: Option<Color>) -> HttpResponse {
    if let Some(color) = fill {
        state.clear_canvas_with_color(color);
    } else {
        state.clear_canvas();
    }
    mutation_ok(state, state.status_message.clone())
}

fn exec_draw_stroke(
    state: &mut PaintAppState,
    tool: StrokeTool,
    color: Option<Color>,
    size: u16,
    tip: crust_core::BrushTip,
    points: &[Point],
) -> HttpResponse {
    state.apply_stroke(tool, color, size, tip, points);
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
    state.apply_shape(ShapeDrawParams {
        kind,
        from,
        to,
        color,
        fill_mode,
        fill_color,
        thickness,
    });
    mutation_ok(state, "Applied shape")
}

fn exec_draw_fill(
    state: &mut PaintAppState,
    x: i32,
    y: i32,
    color: Option<Color>,
) -> Result<HttpResponse, ApiError> {
    state
        .apply_flood_fill(Point::new(x, y), color)
        .map_err(|msg| ApiError::unprocessable("out_of_bounds", msg))?;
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
    state.apply_text(TextDrawParams {
        origin: Point::new(x, y),
        text,
        scale,
        color,
        align,
        outline_width,
        outline_color,
    });
    mutation_ok(state, state.status_message.clone())
}

fn exec_eyedropper(
    state: &mut PaintAppState,
    x: i32,
    y: i32,
    slot: EyedropperSlot,
) -> Result<HttpResponse, ApiError> {
    let primary = matches!(slot, EyedropperSlot::Primary);
    let picked = state
        .apply_eyedropper(Point::new(x, y), primary)
        .ok_or_else(|| {
            ApiError::unprocessable(
                "out_of_bounds",
                format!("Eyedropper point ({x}, {y}) is outside canvas bounds"),
            )
        })?;
    let slot_str = if primary { "primary" } else { "secondary" };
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
    state
        .set_selection_rect(x, y, width, height)
        .map_err(|msg| ApiError::unprocessable("out_of_bounds", msg))?;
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
            state
                .apply_selection_transform(operation)
                .map_err(|()| ApiError::unprocessable("no_selection", "No active selection"))?;
        }
        TransformTarget::Canvas => state.apply_canvas_transform(operation),
    }
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_undo(state: &mut PaintAppState, steps: usize) -> Result<HttpResponse, ApiError> {
    if !state.undo_steps(steps) {
        return Err(ApiError::unprocessable(
            "nothing_to_undo",
            "Nothing on the undo stack",
        ));
    }
    Ok(mutation_ok(state, state.status_message.clone()))
}

fn exec_redo(state: &mut PaintAppState, steps: usize) -> Result<HttpResponse, ApiError> {
    if !state.redo_steps(steps) {
        return Err(ApiError::unprocessable(
            "nothing_to_redo",
            "Nothing on the redo stack",
        ));
    }
    Ok(mutation_ok(state, state.status_message.clone()))
}
