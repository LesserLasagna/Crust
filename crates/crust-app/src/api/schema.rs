//! `OpenAPI` 3.1 request parsing and strict schema validation for `crust-api`.

use crust_core::{Color, ImageTransform, MAX_PNG_DIMENSION, Point};
use serde_json::{Map, Value};

use super::http::ApiError;

pub(super) const MIN_ZOOM: f64 = 0.25;
pub(super) const MAX_ZOOM: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResizeMode {
    Crop,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StrokeKind {
    Pencil,
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShapeKind {
    Line,
    Rect,
    Ellipse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FillMode {
    Outline,
    Filled,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EyedropperSlot {
    Primary,
    Secondary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TransformTarget {
    Auto,
    Selection,
    Canvas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ZoomStep {
    In,
    Out,
    Reset,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ZoomAction {
    Factor(f32),
    Step(ZoomStep),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum ApiCommand {
    Health,
    Meta,
    GetState,
    GetCanvasPng,
    CanvasNew {
        width: u32,
        height: u32,
        fill: Option<Color>,
    },
    CanvasOpen {
        path: String,
    },
    CanvasPlace {
        path: String,
        at: Option<Point>,
        commit: bool,
    },
    CanvasSave {
        path: Option<String>,
    },
    CanvasResize {
        width: u32,
        height: u32,
        mode: ResizeMode,
        fill: Option<Color>,
    },
    CanvasClear {
        fill: Option<Color>,
    },
    DrawStroke {
        tool: StrokeKind,
        color: Option<Color>,
        size: u16,
        tip: crust_core::BrushTip,
        points: Vec<Point>,
    },
    DrawShape {
        kind: ShapeKind,
        from: Point,
        to: Point,
        color: Option<Color>,
        fill_mode: FillMode,
        fill_color: Option<Color>,
        thickness: u16,
    },
    DrawFill {
        x: i32,
        y: i32,
        color: Option<Color>,
    },
    DrawText {
        x: i32,
        y: i32,
        text: String,
        scale: u32,
        color: Option<Color>,
        align: crust_core::TextAlign,
        outline_width: u32,
        outline_color: Option<Color>,
    },
    DrawEyedropper {
        x: i32,
        y: i32,
        slot: EyedropperSlot,
    },
    SelectionSet {
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
    SelectionMove {
        dx: i32,
        dy: i32,
    },
    SelectionCommit,
    SelectionCancel,
    SelectionCut,
    SelectionCopy,
    SelectionPaste {
        at: Option<Point>,
        width: Option<u32>,
        height: Option<u32>,
        alpha: Option<bool>,
    },
    SelectionResize {
        width: u32,
        height: u32,
    },
    SelectionDelete,
    SelectionCrop,
    Transform {
        operation: ImageTransform,
        target: TransformTarget,
    },
    HistoryUndo {
        steps: usize,
    },
    HistoryRedo {
        steps: usize,
    },
    ViewZoom {
        action: ZoomAction,
    },
}

fn bad_json(message: impl Into<String>) -> ApiError {
    ApiError::bad_request("invalid_json", message)
}

fn invalid_param(message: impl Into<String>) -> ApiError {
    ApiError::unprocessable("validation_error", message)
}

pub(super) fn parse_required_object(body: &[u8]) -> Result<Map<String, Value>, ApiError> {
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

pub(super) fn parse_optional_object(body: &[u8]) -> Result<Map<String, Value>, ApiError> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Map::new());
    }
    parse_required_object(body)
}

pub(super) fn reject_unknown_fields(
    map: &Map<String, Value>,
    allowed: &[&str],
) -> Result<(), ApiError> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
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

fn parse_u16_range(value: &Value, name: &str, min: u16, max: u16) -> Result<u16, ApiError> {
    let val = parse_u32_range(value, name, u32::from(min), u32::from(max))?;
    u16::try_from(val).map_err(|_| invalid_param(format!("'{name}' must be in {min}..={max}")))
}

fn parse_dimension(value: &Value, name: &str) -> Result<u32, ApiError> {
    parse_u32_range(value, name, 1, MAX_PNG_DIMENSION)
}

pub(super) fn parse_rgba_hex(raw: &str, name: &str) -> Result<Color, ApiError> {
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

pub(super) fn parse_canvas_new(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["width", "height", "fill"])?;
    let width = parse_dimension(required_field(&map, "width")?, "width")?;
    let height = parse_dimension(required_field(&map, "height")?, "height")?;
    let fill = parse_optional_color(&map, "fill")?;
    Ok(ApiCommand::CanvasNew {
        width,
        height,
        fill,
    })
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

pub(super) fn parse_canvas_open(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["path"])?;
    Ok(ApiCommand::CanvasOpen {
        path: parse_required_path(&map)?,
    })
}

pub(super) fn parse_canvas_place(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["path", "at", "commit"])?;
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
    Ok(ApiCommand::CanvasPlace { path, at, commit })
}

pub(super) fn parse_canvas_save(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_optional_object(body)?;
    reject_unknown_fields(&map, &["path"])?;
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
    Ok(ApiCommand::CanvasSave { path })
}

pub(super) fn parse_canvas_resize(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["width", "height", "mode", "fill"])?;
    let width = parse_dimension(required_field(&map, "width")?, "width")?;
    let height = parse_dimension(required_field(&map, "height")?, "height")?;
    let mode = match map.get("mode") {
        None => ResizeMode::Crop,
        Some(val) => match val.as_str() {
            Some("crop") => ResizeMode::Crop,
            Some("stretch") => ResizeMode::Stretch,
            _ => return Err(invalid_param("'mode' must be 'crop' or 'stretch'")),
        },
    };
    let fill = parse_optional_color(&map, "fill")?;
    Ok(ApiCommand::CanvasResize {
        width,
        height,
        mode,
        fill,
    })
}

pub(super) fn parse_canvas_clear(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_optional_object(body)?;
    reject_unknown_fields(&map, &["fill"])?;
    let fill = parse_optional_color(&map, "fill")?;
    Ok(ApiCommand::CanvasClear { fill })
}

pub(super) fn parse_draw_stroke(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["tool", "color", "size", "tip", "points"])?;
    let tool = match required_field(&map, "tool")?.as_str() {
        Some("pencil") => StrokeKind::Pencil,
        Some("eraser") => StrokeKind::Eraser,
        _ => return Err(invalid_param("'tool' must be 'pencil' or 'eraser'")),
    };
    let color = parse_optional_color(&map, "color")?;
    let size = match map.get("size") {
        None => 1,
        Some(val) => parse_u16_range(val, "size", 1, 64)?,
    };
    let tip = match map.get("tip") {
        None => crust_core::BrushTip::Round,
        Some(val) => val
            .as_str()
            .and_then(crust_core::BrushTip::from_wire)
            .ok_or_else(|| {
                invalid_param(
                    "'tip' must be 'round', 'square', 'pixel_1px', 'diamond', or 'dither'",
                )
            })?,
    };
    let raw_points = required_field(&map, "points")?
        .as_array()
        .ok_or_else(|| invalid_param("'points' must be a non-empty array"))?;
    if raw_points.is_empty() || raw_points.len() > 10_000 {
        return Err(invalid_param(
            "'points' must contain between 1 and 10000 points",
        ));
    }
    let mut points = Vec::with_capacity(raw_points.len());
    for (idx, item) in raw_points.iter().enumerate() {
        points.push(parse_point_value(item, &format!("points[{idx}]"))?);
    }
    Ok(ApiCommand::DrawStroke {
        tool,
        color,
        size,
        tip,
        points,
    })
}

pub(super) fn parse_draw_shape(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(
        &map,
        &[
            "kind",
            "from",
            "to",
            "color",
            "fill_mode",
            "fill_color",
            "thickness",
        ],
    )?;
    let kind = match required_field(&map, "kind")?.as_str() {
        Some("line") => ShapeKind::Line,
        Some("rect") => ShapeKind::Rect,
        Some("ellipse") => ShapeKind::Ellipse,
        _ => return Err(invalid_param("'kind' must be 'line', 'rect', or 'ellipse'")),
    };
    let from = parse_point_value(required_field(&map, "from")?, "from")?;
    let to = parse_point_value(required_field(&map, "to")?, "to")?;
    let color = parse_optional_color(&map, "color")?;
    let fill_mode = match map.get("fill_mode") {
        None => FillMode::Outline,
        Some(val) => match val.as_str() {
            Some("outline") => FillMode::Outline,
            Some("filled") => FillMode::Filled,
            Some("both") => FillMode::Both,
            _ => {
                return Err(invalid_param(
                    "'fill_mode' must be 'outline', 'filled', or 'both'",
                ));
            }
        },
    };
    let fill_color = parse_optional_color(&map, "fill_color")?;
    let thickness = match map.get("thickness") {
        None => 1,
        Some(val) => parse_u16_range(val, "thickness", 1, 64)?,
    };
    Ok(ApiCommand::DrawShape {
        kind,
        from,
        to,
        color,
        fill_mode,
        fill_color,
        thickness,
    })
}

pub(super) fn parse_draw_fill(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["x", "y", "color"])?;
    let x = parse_i32_value(required_field(&map, "x")?, "x")?;
    let y = parse_i32_value(required_field(&map, "y")?, "y")?;
    let color = parse_optional_color(&map, "color")?;
    Ok(ApiCommand::DrawFill { x, y, color })
}

pub(super) fn parse_draw_text(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(
        &map,
        &[
            "x",
            "y",
            "text",
            "scale",
            "color",
            "align",
            "outline_width",
            "outline_color",
        ],
    )?;
    let x = parse_i32_value(required_field(&map, "x")?, "x")?;
    let y = parse_i32_value(required_field(&map, "y")?, "y")?;
    let text = required_field(&map, "text")?
        .as_str()
        .ok_or_else(|| invalid_param("'text' must be a string"))?;
    let char_len = text.chars().count();
    if char_len == 0 || char_len > 4096 {
        return Err(invalid_param("'text' length must be between 1 and 4096"));
    }
    let scale = match map.get("scale") {
        None => 2,
        Some(val) => parse_u32_range(val, "scale", 1, 16)?,
    };
    let color = parse_optional_color(&map, "color")?;
    let align = match map.get("align") {
        None => crust_core::TextAlign::Left,
        Some(val) => val
            .as_str()
            .and_then(crust_core::TextAlign::from_wire)
            .ok_or_else(|| invalid_param("'align' must be 'left', 'center', or 'right'"))?,
    };
    let outline_width = match map.get("outline_width") {
        None => 0,
        Some(val) => parse_u32_range(val, "outline_width", 0, crust_core::MAX_OUTLINE_WIDTH)?,
    };
    let outline_color = parse_optional_color(&map, "outline_color")?;
    Ok(ApiCommand::DrawText {
        x,
        y,
        text: text.to_owned(),
        scale,
        color,
        align,
        outline_width,
        outline_color,
    })
}

pub(super) fn parse_draw_eyedropper(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["x", "y", "slot"])?;
    let x = parse_i32_value(required_field(&map, "x")?, "x")?;
    let y = parse_i32_value(required_field(&map, "y")?, "y")?;
    let slot = match map.get("slot") {
        None => EyedropperSlot::Primary,
        Some(val) => match val.as_str() {
            Some("primary") => EyedropperSlot::Primary,
            Some("secondary") => EyedropperSlot::Secondary,
            _ => return Err(invalid_param("'slot' must be 'primary' or 'secondary'")),
        },
    };
    Ok(ApiCommand::DrawEyedropper { x, y, slot })
}

pub(super) fn parse_selection_set(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["x", "y", "width", "height"])?;
    let x = parse_i32_value(required_field(&map, "x")?, "x")?;
    let y = parse_i32_value(required_field(&map, "y")?, "y")?;
    let width = parse_u32_range(required_field(&map, "width")?, "width", 1, u32::MAX)?;
    let height = parse_u32_range(required_field(&map, "height")?, "height", 1, u32::MAX)?;
    Ok(ApiCommand::SelectionSet {
        x,
        y,
        width,
        height,
    })
}

pub(super) fn parse_selection_move(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["dx", "dy"])?;
    let dx = parse_i32_value(required_field(&map, "dx")?, "dx")?;
    let dy = parse_i32_value(required_field(&map, "dy")?, "dy")?;
    Ok(ApiCommand::SelectionMove { dx, dy })
}

pub(super) fn parse_selection_paste(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_optional_object(body)?;
    reject_unknown_fields(&map, &["at", "width", "height", "alpha"])?;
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
    Ok(ApiCommand::SelectionPaste {
        at,
        width,
        height,
        alpha,
    })
}

pub(super) fn parse_selection_resize(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["width", "height"])?;
    let width = parse_dimension(required_field(&map, "width")?, "width")?;
    let height = parse_dimension(required_field(&map, "height")?, "height")?;
    Ok(ApiCommand::SelectionResize { width, height })
}

pub(super) fn parse_transform(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    reject_unknown_fields(&map, &["operation", "target"])?;
    let operation = match required_field(&map, "operation")?.as_str() {
        Some("flip_horizontal") => ImageTransform::FlipHorizontal,
        Some("flip_vertical") => ImageTransform::FlipVertical,
        Some("rotate_90_cw") => ImageTransform::Rotate90Cw,
        Some("rotate_90_ccw") => ImageTransform::Rotate90Ccw,
        Some("rotate_180") => ImageTransform::Rotate180,
        Some("invert_colors") => ImageTransform::InvertColors,
        _ => {
            return Err(invalid_param(
                "'operation' must be one of flip_horizontal, flip_vertical, rotate_90_cw, rotate_90_ccw, rotate_180, invert_colors",
            ));
        }
    };
    let target = match map.get("target") {
        None => TransformTarget::Auto,
        Some(val) => match val.as_str() {
            Some("auto") => TransformTarget::Auto,
            Some("selection") => TransformTarget::Selection,
            Some("canvas") => TransformTarget::Canvas,
            _ => {
                return Err(invalid_param(
                    "'target' must be 'auto', 'selection', or 'canvas'",
                ));
            }
        },
    };
    Ok(ApiCommand::Transform { operation, target })
}

pub(super) fn parse_history_steps(body: &[u8]) -> Result<usize, ApiError> {
    let map = parse_optional_object(body)?;
    reject_unknown_fields(&map, &["steps"])?;
    let steps = match map.get("steps") {
        None => 1,
        Some(val) => parse_u32_range(val, "steps", 1, 100)?,
    };
    usize::try_from(steps).map_err(|_| invalid_param("'steps' must be in 1..=100"))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "factor is range-checked inside [0.25, 16.0] before casting from f64 to f32"
)]
pub(super) fn parse_view_zoom(body: &[u8]) -> Result<ApiCommand, ApiError> {
    let map = parse_required_object(body)?;
    let has_factor = map.contains_key("factor");
    let has_step = map.contains_key("step");
    match (has_factor, has_step) {
        (true, false) => {
            reject_unknown_fields(&map, &["factor"])?;
            let factor = required_field(&map, "factor")?
                .as_f64()
                .ok_or_else(|| invalid_param("'factor' must be a number in 0.25..=16.0"))?;
            if !factor.is_finite() || !(MIN_ZOOM..=MAX_ZOOM).contains(&factor) {
                return Err(invalid_param("'factor' must be in 0.25..=16.0"));
            }
            Ok(ApiCommand::ViewZoom {
                action: ZoomAction::Factor(factor as f32),
            })
        }
        (false, true) => {
            reject_unknown_fields(&map, &["step"])?;
            let step = match required_field(&map, "step")?.as_str() {
                Some("in") => ZoomStep::In,
                Some("out") => ZoomStep::Out,
                Some("reset") => ZoomStep::Reset,
                _ => return Err(invalid_param("'step' must be 'in', 'out', or 'reset'")),
            };
            Ok(ApiCommand::ViewZoom {
                action: ZoomAction::Step(step),
            })
        }
        _ => Err(invalid_param(
            "Request must provide exactly one of 'factor' or 'step'",
        )),
    }
}
