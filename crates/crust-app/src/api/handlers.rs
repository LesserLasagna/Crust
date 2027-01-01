//! `OpenAPI` 3.1 route dispatch and `PaintAppState` command execution.

use std::io::ErrorKind;
use std::path::PathBuf;

use crust_core::catalog::{OperationId, find_by_path};
use crust_core::{
    Color, ColorSlot, ImageTransform, IoError, PaintOperation, Point, ResizeMode, StrokeTool,
    TransformTarget, ZoomAction, ZoomStep,
};
use serde_json::{Value, json};

use super::http::{ApiError, HttpResponse};
use super::schema::{self, ApiCommand};
use crate::state::{
    CropSelectionError, PaintAppState, PlaceImageError, ShapeDrawParams, TextDrawParams,
};
use crate::updates::{AppMetadata, UpdateCheckState, running_version};

/// Embedded `OpenAPI` 3.1 specification served on `GET /openapi.yaml`.
pub(super) const OPENAPI_YAML: &str = include_str!("../../../../openapi/crust-api.yaml");

/// Dispatch target resolved for an incoming HTTP request.
#[derive(Debug)]
pub(super) enum RouteDispatch {
    OpenApiYaml,
    UpdatesCheck,
    Bridge(ApiCommand),
}

/// Resolves every `OpenAPI` route through `crust_core::catalog`, shared by both the HTTP server
/// and the contract parity test suite.
pub(super) fn resolve_route(
    method: &str,
    path: &str,
    body: &[u8],
) -> Result<RouteDispatch, ApiError> {
    let Some(spec) = find_by_path(path) else {
        return Err(ApiError::not_found(
            "route_not_found",
            format!("Unknown route: {method} {path}"),
        ));
    };
    if spec.method.as_str() != method {
        return Err(ApiError::method_not_allowed(spec.method.as_str()));
    }
    match spec.id {
        OperationId::OpenApiSpec => Ok(RouteDispatch::OpenApiYaml),
        OperationId::UpdatesCheck => Ok(RouteDispatch::UpdatesCheck),
        _ => parse_route(method, path, body).map(RouteDispatch::Bridge),
    }
}

pub(super) fn parse_route(method: &str, path: &str, body: &[u8]) -> Result<ApiCommand, ApiError> {
    let Some(spec) = find_by_path(path) else {
        return Err(ApiError::not_found(
            "route_not_found",
            format!("Unknown route: {method} {path}"),
        ));
    };
    if spec.method.as_str() != method {
        return Err(ApiError::method_not_allowed(spec.method.as_str()));
    }
    match spec.id {
        OperationId::Meta => Ok(ApiCommand::Meta),
        OperationId::CanvasPng => Ok(ApiCommand::GetCanvasPng),
        OperationId::OpenApiSpec | OperationId::UpdatesCheck => Err(ApiError::not_found(
            "route_not_found",
            format!("Unknown route: {method} {path}"),
        )),
        id => schema::parse_operation(id, body).map(ApiCommand::Op),
    }
}

pub(super) fn format_rgba_hex(color: Color) -> String {
    color.to_hex_rgba()
}

pub(super) fn state_to_json(state: &PaintAppState) -> Value {
    let selection = state.active_selection_rect().map(|(x, y, width, height)| {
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
        "active_tool": state.tool.as_str(),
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
        ApiCommand::GetCanvasPng => {
            let png = state.canvas.to_png_bytes().map_err(|err| {
                ApiError::service_unavailable("png_encode_failed", err.to_string())
            })?;
            Ok(HttpResponse::ok_png(png))
        }
        ApiCommand::Op(op) => execute_operation(state, op),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "zoom factor is range-checked inside [MIN_ZOOM, MAX_ZOOM] during schema parsing"
)]
fn execute_operation(
    state: &mut PaintAppState,
    op: PaintOperation,
) -> Result<HttpResponse, ApiError> {
    match op {
        PaintOperation::Health => Ok(HttpResponse::ok_json(&json!({
            "ok": true,
            "pid": std::process::id(),
            "version": running_version(),
        }))),
        PaintOperation::State => Ok(HttpResponse::ok_json(&state_to_json(state))),
        PaintOperation::CanvasNew(spec) => {
            exec_canvas_new(state, spec.width, spec.height, spec.fill)
        }
        PaintOperation::CanvasOpen(path) => exec_canvas_open(state, &path),
        PaintOperation::CanvasPlace { path, at, commit } => {
            exec_canvas_place(state, &path, at, commit)
        }
        PaintOperation::CanvasSave(path) => exec_canvas_save(state, path),
        PaintOperation::CanvasResize {
            width,
            height,
            mode,
            fill,
        } => exec_canvas_resize(state, width, height, mode, fill),
        PaintOperation::CanvasClear(fill) => Ok(exec_canvas_clear(state, fill)),
        PaintOperation::DrawStroke(_)
        | PaintOperation::DrawShape(_)
        | PaintOperation::DrawFill { .. }
        | PaintOperation::DrawText(_)
        | PaintOperation::DrawEyedropper { .. } => exec_draw_command(state, op),
        PaintOperation::SelectionSet { .. }
        | PaintOperation::SelectionMove { .. }
        | PaintOperation::SelectionCommit
        | PaintOperation::SelectionCancel
        | PaintOperation::SelectionCut
        | PaintOperation::SelectionCopy
        | PaintOperation::SelectionPaste { .. }
        | PaintOperation::SelectionResize { .. }
        | PaintOperation::SelectionDelete
        | PaintOperation::SelectionCrop => exec_selection_command(state, &op),
        PaintOperation::Transform { operation, target } => exec_transform(state, operation, target),
        PaintOperation::HistoryUndo { steps } => exec_undo(state, steps as usize),
        PaintOperation::HistoryRedo { steps } => exec_redo(state, steps as usize),
        PaintOperation::ViewZoom { action } => {
            match action {
                ZoomAction::Factor(factor) => state.set_zoom(factor as f32),
                ZoomAction::Step(ZoomStep::In) => state.zoom_in(),
                ZoomAction::Step(ZoomStep::Out) => state.zoom_out(),
                ZoomAction::Step(ZoomStep::Reset) => state.reset_zoom(),
            }
            Ok(HttpResponse::ok_json(&state_to_json(state)))
        }
    }
}

fn exec_draw_command(
    state: &mut PaintAppState,
    op: PaintOperation,
) -> Result<HttpResponse, ApiError> {
    match op {
        PaintOperation::DrawStroke(spec) => Ok(exec_draw_stroke(
            state,
            spec.tool,
            spec.color,
            spec.size,
            spec.tip,
            &spec.points,
        )),
        PaintOperation::DrawShape(spec) => {
            state.apply_shape(ShapeDrawParams {
                kind: spec.kind,
                from: spec.from,
                to: spec.to,
                color: spec.color,
                fill_mode: spec.fill_mode,
                fill_color: spec.fill_color,
                thickness: spec.thickness,
            });
            Ok(mutation_ok(state, "Applied shape"))
        }
        PaintOperation::DrawFill { x, y, color } => exec_draw_fill(state, x, y, color),
        PaintOperation::DrawText(spec) => Ok(exec_draw_text(
            state,
            spec.x,
            spec.y,
            &spec.text,
            spec.scale,
            spec.color,
            spec.align,
            spec.outline_width,
            spec.outline_color,
        )),
        PaintOperation::DrawEyedropper { x, y, slot } => exec_eyedropper(state, x, y, slot),
        _ => Err(ApiError::bad_request(
            "invalid_command",
            "Unsupported draw command",
        )),
    }
}

fn exec_selection_command(
    state: &mut PaintAppState,
    op: &PaintOperation,
) -> Result<HttpResponse, ApiError> {
    match *op {
        PaintOperation::SelectionSet {
            x,
            y,
            width,
            height,
        } => exec_selection_set(state, x, y, width, height),
        PaintOperation::SelectionMove { dx, dy } => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.move_active_selection_by(dx, dy);
            Ok(mutation_ok(state, "Moved selection"))
        }
        PaintOperation::SelectionCommit => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.commit_floating_selection();
            Ok(mutation_ok(state, "Committed selection"))
        }
        PaintOperation::SelectionCancel => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.cancel_selection_or_drag();
            Ok(mutation_ok(state, "Canceled selection"))
        }
        PaintOperation::SelectionCut => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.cut_selection();
            Ok(mutation_ok(state, state.status_message.clone()))
        }
        PaintOperation::SelectionCopy => {
            state.copy_selection();
            Ok(mutation_ok(state, state.status_message.clone()))
        }
        PaintOperation::SelectionPaste {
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
        PaintOperation::SelectionResize { width, height } => {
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
        PaintOperation::SelectionDelete => {
            if state.selection.is_none() {
                return Err(ApiError::unprocessable(
                    "no_selection",
                    "No active selection",
                ));
            }
            state.delete_selection();
            Ok(mutation_ok(state, state.status_message.clone()))
        }
        PaintOperation::SelectionCrop => exec_selection_crop(state),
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
    slot: ColorSlot,
) -> Result<HttpResponse, ApiError> {
    let primary = matches!(slot, ColorSlot::Primary);
    let picked = state
        .apply_eyedropper(Point::new(x, y), primary)
        .ok_or_else(|| {
            ApiError::unprocessable(
                "out_of_bounds",
                format!("Eyedropper point ({x}, {y}) is outside canvas bounds"),
            )
        })?;
    Ok(HttpResponse::ok_json(&json!({
        "ok": true,
        "color": format_rgba_hex(picked),
        "slot": slot.as_str(),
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
