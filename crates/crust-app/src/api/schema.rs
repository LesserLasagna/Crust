//! `OpenAPI` 3.1 request parsing and strict schema validation driven by `crust_core::catalog`.

use crust_core::catalog::{OperationId, operation};
use crust_core::{
    BrushTip, CanvasSpec, Color, ColorSlot, DEFAULT_TEXT_SCALE, FillMode, ImageTransform,
    MAX_BRUSH_SIZE, MAX_HISTORY_STEPS, MAX_OUTLINE_WIDTH, MAX_PNG_DIMENSION, MAX_STROKE_POINTS,
    MAX_TEXT_CHARS, MAX_TEXT_SCALE, MAX_ZOOM, MIN_BRUSH_SIZE, MIN_HISTORY_STEPS, MIN_TEXT_SCALE,
    MIN_ZOOM, PaintOperation, Point, ResizeMode, ShapeKind, ShapeSpec, StrokeSpec, StrokeTool,
    TextAlign, TextSpec, TransformTarget, ZoomAction, ZoomStep,
};
use serde_json::{Map, Value};

use super::http::ApiError;

/// Parsed command dispatched across the desktop API bridge.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ApiCommand {
    Meta,
    GetCanvasPng,
    Op(PaintOperation),
}

fn bad_json(message: impl Into<String>) -> ApiError {
    ApiError::bad_request("invalid_json", message)
}

fn invalid_param(message: impl Into<String>) -> ApiError {
    ApiError::unprocessable("validation_error", message)
}

fn parse_required_object(body: &[u8]) -> Result<Map<String, Value>, ApiError> {
    if body.is_empty() {
        return Err(bad_json("Request body must be a JSON object"));
    }
    let value: Value =
        serde_json::from_slice(body).map_err(|err| bad_json(format!("Malformed JSON: {err}")))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(invalid_param("Request body must be a JSON object")),
    }
}

fn parse_optional_object(body: &[u8]) -> Result<Map<String, Value>, ApiError> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Map::new());
    }
    parse_required_object(body)
}

fn reject_unknown_fields(map: &Map<String, Value>, allowed: &[&str]) -> Result<(), ApiError> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(invalid_param(format!("Unknown field '{key}'")));
        }
    }
    Ok(())
}

fn reject_unknown_op_fields(map: &Map<String, Value>, id: OperationId) -> Result<(), ApiError> {
    let spec = operation(id)
        .ok_or_else(|| invalid_param("Unknown operation specification in catalogue"))?;
    for key in map.keys() {
        if !spec.has_api_field(key) {
            return Err(invalid_param(format!("Unknown field '{key}'")));
        }
    }
    Ok(())
}

fn required_field<'a>(map: &'a Map<String, Value>, key: &str) -> Result<&'a Value, ApiError> {
    map.get(key)
        .ok_or_else(|| invalid_param(format!("Missing required field '{key}'")))
}

fn parse_i32_value(value: &Value, name: &str) -> Result<i32, ApiError> {
    let raw = value
        .as_i64()
        .ok_or_else(|| invalid_param(format!("'{name}' must be an integer")))?;
    i32::try_from(raw)
        .map_err(|_| invalid_param(format!("'{name}' is outside 32-bit integer bounds")))
}

fn parse_u32_range(value: &Value, name: &str, min: u32, max: u32) -> Result<u32, ApiError> {
    let raw = value
        .as_u64()
        .ok_or_else(|| invalid_param(format!("'{name}' must be an integer in {min}..={max}")))?;
    let parsed = u32::try_from(raw)
        .map_err(|_| invalid_param(format!("'{name}' must be in {min}..={max}")))?;
    if parsed < min || parsed > max {
        return Err(invalid_param(format!(
            "'{name}' must be in {min}..={max}, got {parsed}"
        )));
    }
    Ok(parsed)
}

fn parse_u16_range(value: &Value, name: &str, min: u32, max: u32) -> Result<u16, ApiError> {
    let val = parse_u32_range(value, name, min, max)?;
    u16::try_from(val).map_err(|_| invalid_param(format!("'{name}' must be in {min}..={max}")))
}

fn parse_dimension(value: &Value, name: &str) -> Result<u32, ApiError> {
    parse_u32_range(value, name, 1, MAX_PNG_DIMENSION)
}

fn parse_rgba_hex(raw: &str, name: &str) -> Result<Color, ApiError> {
    Color::from_hex_rgba(raw)
        .ok_or_else(|| invalid_param(format!("'{name}' must match #RRGGBB or #RRGGBBAA")))
}

fn parse_optional_color(map: &Map<String, Value>, key: &str) -> Result<Option<Color>, ApiError> {
    match map.get(key) {
        None => Ok(None),
        Some(value) => {
            let text = value
                .as_str()
                .ok_or_else(|| invalid_param(format!("'{key}' must be a hex color string")))?;
            parse_rgba_hex(text, key).map(Some)
        }
    }
}

fn parse_point_value(value: &Value, name: &str) -> Result<Point, ApiError> {
    let obj = value
        .as_object()
        .ok_or_else(|| invalid_param(format!("'{name}' must be an object with x and y")))?;
    reject_unknown_fields(obj, &["x", "y"])?;
    let x = parse_i32_value(required_field(obj, "x")?, "x")?;
    let y = parse_i32_value(required_field(obj, "y")?, "y")?;
    Ok(Point::new(x, y))
}

fn parse_required_path(map: &Map<String, Value>) -> Result<String, ApiError> {
    let path = required_field(map, "path")?
        .as_str()
        .ok_or_else(|| invalid_param("'path' must be a string"))?;
    if path.is_empty() {
        return Err(invalid_param("'path' must not be empty"));
    }
    Ok(path.to_owned())
}

/// Parses and validates the JSON body for a shared catalogue [`OperationId`].
pub(super) fn parse_operation(id: OperationId, body: &[u8]) -> Result<PaintOperation, ApiError> {
    match id {
        OperationId::Health => Ok(PaintOperation::Health),
        OperationId::StateGet => Ok(PaintOperation::State),
        OperationId::CanvasNew => parse_canvas_new(body),
        OperationId::CanvasOpen => parse_canvas_open(body),
        OperationId::CanvasPlace => parse_canvas_place(body),
        OperationId::CanvasSave => parse_canvas_save(body),
        OperationId::CanvasResize => parse_canvas_resize(body),
        OperationId::CanvasClear => parse_canvas_clear(body),
        OperationId::DrawStroke => parse_draw_stroke(body),
        OperationId::DrawShape => parse_draw_shape(body),
        OperationId::DrawFill => parse_draw_fill(body),
        OperationId::DrawText => parse_draw_text(body),
        OperationId::DrawEyedropper => parse_draw_eyedropper(body),
        OperationId::SelectionSet => parse_selection_set(body),
        OperationId::SelectionMove => parse_selection_move(body),
        OperationId::SelectionCommit => parse_empty_op(id, body, PaintOperation::SelectionCommit),
        OperationId::SelectionCancel => parse_empty_op(id, body, PaintOperation::SelectionCancel),
        OperationId::SelectionCut => parse_empty_op(id, body, PaintOperation::SelectionCut),
        OperationId::SelectionCopy => parse_empty_op(id, body, PaintOperation::SelectionCopy),
        OperationId::SelectionPaste => parse_selection_paste(body),
        OperationId::SelectionResize => parse_selection_resize(body),
        OperationId::SelectionDelete => parse_empty_op(id, body, PaintOperation::SelectionDelete),
        OperationId::SelectionCrop => parse_empty_op(id, body, PaintOperation::SelectionCrop),
        OperationId::TransformApply => parse_transform(body),
        OperationId::HistoryUndo => Ok(PaintOperation::HistoryUndo {
            steps: parse_history_steps(id, body)?,
        }),
        OperationId::HistoryRedo => Ok(PaintOperation::HistoryRedo {
            steps: parse_history_steps(id, body)?,
        }),
        OperationId::ViewZoom => parse_view_zoom(body),
        OperationId::OpenApiSpec
        | OperationId::Meta
        | OperationId::UpdatesCheck
        | OperationId::CanvasPng => Err(ApiError::bad_request(
            "invalid_command",
            "Operation is not dispatched as a PaintOperation",
        )),
    }
}

fn parse_empty_op(
    id: OperationId,
    body: &[u8],
    op: PaintOperation,
) -> Result<PaintOperation, ApiError> {
    let map = parse_optional_object(body)?;
    reject_unknown_op_fields(&map, id)?;
    Ok(op)
}

fn parse_canvas_new(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::CanvasNew)?;
    Ok(PaintOperation::CanvasNew(CanvasSpec {
        width: parse_dimension(required_field(&map, "width")?, "width")?,
        height: parse_dimension(required_field(&map, "height")?, "height")?,
        fill: parse_optional_color(&map, "fill")?,
    }))
}

fn parse_canvas_open(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::CanvasOpen)?;
    Ok(PaintOperation::CanvasOpen(parse_required_path(&map)?))
}

fn parse_canvas_place(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::CanvasPlace)?;
    let path = parse_required_path(&map)?;
    let at = match map.get("at") {
        None => None,
        Some(val) => Some(parse_point_value(val, "at")?),
    };
    let commit = match map.get("commit") {
        None => false,
        Some(val) => val
            .as_bool()
            .ok_or_else(|| invalid_param("'commit' must be a boolean"))?,
    };
    Ok(PaintOperation::CanvasPlace { path, at, commit })
}

fn parse_canvas_save(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_optional_object(body)?;
    reject_unknown_op_fields(&map, OperationId::CanvasSave)?;
    let path = match map.get("path") {
        None | Some(Value::Null) => None,
        Some(val) => {
            let text = val
                .as_str()
                .ok_or_else(|| invalid_param("'path' must be a string or null"))?;
            if text.is_empty() {
                return Err(invalid_param("'path' must not be empty"));
            }
            Some(text.to_owned())
        }
    };
    Ok(PaintOperation::CanvasSave(path))
}

fn parse_canvas_resize(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::CanvasResize)?;
    let width = parse_dimension(required_field(&map, "width")?, "width")?;
    let height = parse_dimension(required_field(&map, "height")?, "height")?;
    let mode = match map.get("mode") {
        None => ResizeMode::Crop,
        Some(val) => val
            .as_str()
            .and_then(ResizeMode::from_wire)
            .ok_or_else(|| invalid_param("'mode' must be 'crop' or 'stretch'"))?,
    };
    let fill = parse_optional_color(&map, "fill")?;
    Ok(PaintOperation::CanvasResize {
        width,
        height,
        mode,
        fill,
    })
}

fn parse_canvas_clear(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_optional_object(body)?;
    reject_unknown_op_fields(&map, OperationId::CanvasClear)?;
    Ok(PaintOperation::CanvasClear(parse_optional_color(
        &map, "fill",
    )?))
}

fn parse_draw_stroke(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::DrawStroke)?;
    let tool = required_field(&map, "tool")?
        .as_str()
        .and_then(StrokeTool::from_wire)
        .ok_or_else(|| invalid_param("'tool' must be 'pencil' or 'eraser'"))?;
    let color = parse_optional_color(&map, "color")?;
    let size = match map.get("size") {
        None => 1,
        Some(val) => parse_u16_range(val, "size", MIN_BRUSH_SIZE, MAX_BRUSH_SIZE)?,
    };
    let tip = match map.get("tip") {
        None => BrushTip::Round,
        Some(val) => val.as_str().and_then(BrushTip::from_wire).ok_or_else(|| {
            invalid_param("'tip' must be 'round', 'square', 'pixel_1px', 'diamond', or 'dither'")
        })?,
    };
    let raw_points = required_field(&map, "points")?
        .as_array()
        .ok_or_else(|| invalid_param("'points' must be a non-empty array"))?;
    if raw_points.is_empty() || raw_points.len() > MAX_STROKE_POINTS {
        return Err(invalid_param(format!(
            "'points' must contain between 1 and {MAX_STROKE_POINTS} points"
        )));
    }
    let mut points = Vec::with_capacity(raw_points.len());
    for (idx, item) in raw_points.iter().enumerate() {
        points.push(parse_point_value(item, &format!("points[{idx}]"))?);
    }
    Ok(PaintOperation::DrawStroke(StrokeSpec {
        tool,
        color,
        size,
        tip,
        points,
    }))
}

fn parse_draw_shape(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::DrawShape)?;
    let kind = required_field(&map, "kind")?
        .as_str()
        .and_then(ShapeKind::from_wire)
        .ok_or_else(|| invalid_param("'kind' must be 'line', 'rect', or 'ellipse'"))?;
    let from = parse_point_value(required_field(&map, "from")?, "from")?;
    let to = parse_point_value(required_field(&map, "to")?, "to")?;
    let color = parse_optional_color(&map, "color")?;
    let fill_mode = match map.get("fill_mode") {
        None => FillMode::Outline,
        Some(val) => val
            .as_str()
            .and_then(FillMode::from_wire)
            .ok_or_else(|| invalid_param("'fill_mode' must be 'outline', 'filled', or 'both'"))?,
    };
    let fill_color = parse_optional_color(&map, "fill_color")?;
    let thickness = match map.get("thickness") {
        None => 1,
        Some(val) => parse_u16_range(val, "thickness", MIN_BRUSH_SIZE, MAX_BRUSH_SIZE)?,
    };
    Ok(PaintOperation::DrawShape(ShapeSpec {
        kind,
        from,
        to,
        color,
        fill_mode,
        fill_color,
        thickness,
    }))
}

fn parse_draw_fill(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::DrawFill)?;
    let x = parse_i32_value(required_field(&map, "x")?, "x")?;
    let y = parse_i32_value(required_field(&map, "y")?, "y")?;
    let color = parse_optional_color(&map, "color")?;
    Ok(PaintOperation::DrawFill { x, y, color })
}

fn parse_draw_text(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::DrawText)?;
    let x = parse_i32_value(required_field(&map, "x")?, "x")?;
    let y = parse_i32_value(required_field(&map, "y")?, "y")?;
    let text = required_field(&map, "text")?
        .as_str()
        .ok_or_else(|| invalid_param("'text' must be a string"))?;
    let char_len = text.chars().count();
    if char_len == 0 || char_len > MAX_TEXT_CHARS {
        return Err(invalid_param(format!(
            "'text' length must be between 1 and {MAX_TEXT_CHARS}"
        )));
    }
    let scale = match map.get("scale") {
        None => DEFAULT_TEXT_SCALE,
        Some(val) => parse_u32_range(val, "scale", MIN_TEXT_SCALE, MAX_TEXT_SCALE)?,
    };
    let color = parse_optional_color(&map, "color")?;
    let align = match map.get("align") {
        None => TextAlign::Left,
        Some(val) => val
            .as_str()
            .and_then(TextAlign::from_wire)
            .ok_or_else(|| invalid_param("'align' must be 'left', 'center', or 'right'"))?,
    };
    let outline_width = match map.get("outline_width") {
        None => 0,
        Some(val) => parse_u32_range(val, "outline_width", 0, MAX_OUTLINE_WIDTH)?,
    };
    let outline_color = parse_optional_color(&map, "outline_color")?;
    Ok(PaintOperation::DrawText(TextSpec {
        x,
        y,
        text: text.to_owned(),
        scale,
        color,
        align,
        outline_width,
        outline_color,
    }))
}

fn parse_draw_eyedropper(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::DrawEyedropper)?;
    let x = parse_i32_value(required_field(&map, "x")?, "x")?;
    let y = parse_i32_value(required_field(&map, "y")?, "y")?;
    let slot = match map.get("slot") {
        None => ColorSlot::Primary,
        Some(val) => val
            .as_str()
            .and_then(ColorSlot::from_wire)
            .ok_or_else(|| invalid_param("'slot' must be 'primary' or 'secondary'"))?,
    };
    Ok(PaintOperation::DrawEyedropper { x, y, slot })
}

fn parse_selection_set(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::SelectionSet)?;
    Ok(PaintOperation::SelectionSet {
        x: parse_i32_value(required_field(&map, "x")?, "x")?,
        y: parse_i32_value(required_field(&map, "y")?, "y")?,
        width: parse_u32_range(required_field(&map, "width")?, "width", 1, u32::MAX)?,
        height: parse_u32_range(required_field(&map, "height")?, "height", 1, u32::MAX)?,
    })
}

fn parse_selection_move(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::SelectionMove)?;
    Ok(PaintOperation::SelectionMove {
        dx: parse_i32_value(required_field(&map, "dx")?, "dx")?,
        dy: parse_i32_value(required_field(&map, "dy")?, "dy")?,
    })
}

fn parse_selection_paste(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_optional_object(body)?;
    reject_unknown_op_fields(&map, OperationId::SelectionPaste)?;
    let at = match map.get("at") {
        None => None,
        Some(val) => Some(parse_point_value(val, "at")?),
    };
    let width = match map.get("width") {
        None => None,
        Some(val) => Some(parse_dimension(val, "width")?),
    };
    let height = match map.get("height") {
        None => None,
        Some(val) => Some(parse_dimension(val, "height")?),
    };
    if width.is_some() != height.is_some() {
        return Err(ApiError::bad_request(
            "invalid_params",
            "Both 'width' and 'height' must be provided together",
        ));
    }
    let alpha = match map.get("alpha") {
        None => None,
        Some(val) => Some(
            val.as_bool()
                .ok_or_else(|| invalid_param("'alpha' must be a boolean"))?,
        ),
    };
    Ok(PaintOperation::SelectionPaste {
        at,
        width,
        height,
        alpha,
    })
}

fn parse_selection_resize(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::SelectionResize)?;
    Ok(PaintOperation::SelectionResize {
        width: parse_dimension(required_field(&map, "width")?, "width")?,
        height: parse_dimension(required_field(&map, "height")?, "height")?,
    })
}

fn parse_transform(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_op_fields(&map, OperationId::TransformApply)?;
    let operation = required_field(&map, "operation")?
        .as_str()
        .and_then(ImageTransform::from_wire)
        .ok_or_else(|| {
            invalid_param(
                "'operation' must be one of flip_horizontal, flip_vertical, rotate_90_cw, rotate_90_ccw, rotate_180, invert_colors",
            )
        })?;
    let target = match map.get("target") {
        None => TransformTarget::Auto,
        Some(val) => val
            .as_str()
            .and_then(TransformTarget::from_wire)
            .ok_or_else(|| invalid_param("'target' must be 'auto', 'selection', or 'canvas'"))?,
    };
    Ok(PaintOperation::Transform { operation, target })
}

fn parse_history_steps(id: OperationId, body: &[u8]) -> Result<u32, ApiError> {
    let map = parse_optional_object(body)?;
    reject_unknown_op_fields(&map, id)?;
    map.get("steps").map_or(Ok(1), |val| {
        parse_u32_range(val, "steps", MIN_HISTORY_STEPS, MAX_HISTORY_STEPS)
    })
}

fn parse_view_zoom(body: &[u8]) -> Result<PaintOperation, ApiError> {
    let map = parse_required_object(body)?;
    let has_factor = map.contains_key("factor");
    let has_step = map.contains_key("step");
    let min_zoom = f64::from(MIN_ZOOM);
    let max_zoom = f64::from(MAX_ZOOM);
    match (has_factor, has_step) {
        (true, false) => {
            reject_unknown_fields(&map, &["factor"])?;
            let factor = required_field(&map, "factor")?.as_f64().ok_or_else(|| {
                invalid_param(format!(
                    "'factor' must be a number in {MIN_ZOOM}..={MAX_ZOOM}"
                ))
            })?;
            if !factor.is_finite() || !(min_zoom..=max_zoom).contains(&factor) {
                return Err(invalid_param(format!(
                    "'factor' must be in {MIN_ZOOM}..={MAX_ZOOM}"
                )));
            }
            Ok(PaintOperation::ViewZoom {
                action: ZoomAction::Factor(factor),
            })
        }
        (false, true) => {
            reject_unknown_fields(&map, &["step"])?;
            let step = required_field(&map, "step")?
                .as_str()
                .and_then(ZoomStep::from_wire)
                .ok_or_else(|| invalid_param("'step' must be 'in', 'out', or 'reset'"))?;
            Ok(PaintOperation::ViewZoom {
                action: ZoomAction::Step(step),
            })
        }
        _ => Err(invalid_param(
            "Request must provide exactly one of 'factor' or 'step'",
        )),
    }
}
