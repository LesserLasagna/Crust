//! Command-line argument parsing and validation driven by `crust_core::catalog`.

use std::fmt;
use std::path::PathBuf;

use crust_core::catalog::{OperationId, OperationSpec, find_by_cli_command};
use crust_core::{
    BrushTip, CanvasPlaceSpec, CanvasResizeSpec, CanvasSpec, Color, ColorSlot, DEFAULT_TEXT_SCALE,
    DrawFillSpec, EyedropperSpec, FillMode, ImageTransform, MAX_BRUSH_SIZE, MAX_HISTORY_STEPS,
    MAX_OUTLINE_WIDTH, MAX_PNG_DIMENSION, MAX_STROKE_POINTS, MAX_TEXT_CHARS, MAX_TEXT_SCALE,
    MAX_ZOOM, MIN_BRUSH_SIZE, MIN_HISTORY_STEPS, MIN_TEXT_SCALE, MIN_ZOOM, PaintOperation, Point,
    ResizeMode, ShapeKind, ShapeSpec, StrokeSpec, StrokeTool, TextAlign, TextSpec, TransformTarget,
    ZoomAction, ZoomStep,
};

/// Complete usage help text printed by `--help` / `-h`.
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) const USAGE: &str = "\
Usage: crust-cli [GLOBAL OPTIONS] <COMMAND>

Global Options:
  --json                 Emit structured JSON output on stdout
  --file <path.png>      Run offline headless against a PNG file via crust-core
  --session <path.json>  Override session discovery file path
  --url <base-url>       Override loopback server URL (e.g. http://127.0.0.1:49152)
  --token <bearer>       Override Bearer token (or CRUST_API_TOKEN)
  -h, --help             Show this help message
  -V, --version          Print version

Commands:
  health                 Check live crust-api readiness
  state                  Inspect canvas metadata, tool state, and selection
  version                Print build version, license, and wiki/release URLs
  update check           Explicitly check GitHub Releases for a newer version
  openapi                Print the embedded OpenAPI 3.1 YAML specification
  canvas <new|open|place|save|resize|clear|png> ...
    (new/resize: 1..=16384 per side, width * height * 4 <= 64 MiB)
  draw <stroke|shape|fill|text|eyedropper> ...
    (stroke: [--tip round|square|pixel_1px|diamond|dither])
  select <set|move|commit|cancel|cut|copy|paste|resize|delete|crop> ...
  transform <op> [--target auto|selection|canvas]
  history <undo|redo> [--steps N]
  view zoom <--factor F | --step in|out|reset>
";

/// Global flags parsed before or after subcommand arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) struct GlobalOpts {
    /// Output machine-readable JSON on stdout.
    pub(crate) json: bool,
    /// Target PNG file for offline headless execution.
    pub(crate) file: Option<PathBuf>,
    /// Explicit path to `session.json`.
    pub(crate) session: Option<PathBuf>,
    /// Explicit base URL overriding `session.json`.
    pub(crate) url: Option<String>,
    /// Explicit Bearer token overriding `session.json`.
    pub(crate) token: Option<String>,
    /// Whether help was requested.
    pub(crate) help: bool,
    /// Whether version output was requested.
    pub(crate) version: bool,
}

#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum Command {
    Help,
    VersionFlag,
    Version,
    UpdateCheck,
    OpenApi,
    CanvasPng { out: Option<PathBuf> },
    Op(PaintOperation),
}

#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) struct ParsedCli {
    pub(crate) opts: GlobalOpts,
    pub(crate) command: Command,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) struct CliUsageError(pub(crate) String);

impl fmt::Display for CliUsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn usage_err(msg: impl Into<String>) -> CliUsageError {
    CliUsageError(msg.into())
}

#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn format_color_hex(color: Color) -> String {
    color.to_hex_rgba()
}

fn parse_color_hex(raw: &str, flag: &str) -> Result<Color, CliUsageError> {
    Color::from_hex_rgba(raw)
        .ok_or_else(|| usage_err(format!("{flag} must match #RRGGBB or #RRGGBBAA")))
}

fn take_value<'a>(
    args: &'a [String],
    idx: &mut usize,
    flag: &str,
) -> Result<&'a str, CliUsageError> {
    let val = args
        .get(*idx)
        .ok_or_else(|| usage_err(format!("Missing value after {flag}")))?;
    *idx += 1;
    Ok(val.as_str())
}

fn field_name(spec: &OperationSpec, flag: &str) -> Option<&'static str> {
    spec.field_by_cli_flag(flag).map(|f| f.name)
}

fn strip_global_flags(args: &[String]) -> Result<(GlobalOpts, Vec<String>), CliUsageError> {
    let mut opts = GlobalOpts::default();
    let mut rest = Vec::with_capacity(args.len());
    let mut idx = 0_usize;

    while let Some(arg) = args.get(idx) {
        idx += 1;
        match arg.as_str() {
            "-h" | "--help" => opts.help = true,
            "-V" | "--version" if rest.is_empty() => opts.version = true,
            "--json" => opts.json = true,
            "--file" => opts.file = Some(PathBuf::from(take_value(args, &mut idx, "--file")?)),
            "--session" => {
                opts.session = Some(PathBuf::from(take_value(args, &mut idx, "--session")?));
            }
            "--url" => opts.url = Some(take_value(args, &mut idx, "--url")?.to_owned()),
            "--token" => opts.token = Some(take_value(args, &mut idx, "--token")?.to_owned()),
            _ => rest.push(arg.clone()),
        }
    }

    if opts.file.is_some() && (opts.url.is_some() || opts.session.is_some() || opts.token.is_some())
    {
        return Err(usage_err(
            "--file headless mode cannot be combined with --url, --token, or --session",
        ));
    }

    Ok((opts, rest))
}

#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn parse_args(args: &[String]) -> Result<ParsedCli, CliUsageError> {
    let (opts, rest) = strip_global_flags(args)?;
    if opts.help {
        return Ok(ParsedCli {
            opts,
            command: Command::Help,
        });
    }
    if opts.version {
        return Ok(ParsedCli {
            opts,
            command: Command::VersionFlag,
        });
    }
    let Some(first) = rest.first().map(String::as_str) else {
        return Err(usage_err("Missing subcommand (pass --help for usage)"));
    };
    let (spec, tail) = resolve_cli_operation(first, rest.get(1..).unwrap_or_default())?;
    let command = dispatch_operation(spec, tail)?;
    Ok(ParsedCli { opts, command })
}

fn resolve_cli_operation<'a>(
    first: &str,
    after_first: &'a [String],
) -> Result<(&'static OperationSpec, &'a [String]), CliUsageError> {
    if let Some(spec) = find_by_cli_command(&[first]) {
        return Ok((spec, after_first));
    }
    match first {
        "update" | "canvas" | "draw" | "select" | "history" | "view" => {
            let Some(sub) = after_first.first().map(String::as_str) else {
                let usage = match first {
                    "update" => "Usage: crust-cli update check",
                    "canvas" => "Usage: crust-cli canvas <new|open|place|save|resize|clear|png>",
                    "draw" => "Usage: crust-cli draw <stroke|shape|fill|text|eyedropper>",
                    "select" => {
                        "Usage: crust-cli select <set|move|commit|cancel|cut|copy|paste|delete|crop>"
                    }
                    "history" => "Usage: crust-cli history <undo|redo> [--steps N]",
                    _ => "Usage: crust-cli view zoom <--factor F | --step in|out|reset>",
                };
                return Err(usage_err(usage));
            };
            let spec = find_by_cli_command(&[first, sub])
                .ok_or_else(|| usage_err(format!("Unknown {first} subcommand '{sub}'")))?;
            Ok((spec, after_first.get(1..).unwrap_or_default()))
        }
        other => Err(usage_err(format!("Unknown command '{other}'"))),
    }
}

fn dispatch_operation(
    spec: &'static OperationSpec,
    args: &[String],
) -> Result<Command, CliUsageError> {
    let cmd_name = spec.cli_command.join(" ");
    match spec.id {
        OperationId::Health => {
            reject_extra(args, &cmd_name)?;
            Ok(Command::Op(PaintOperation::Health))
        }
        OperationId::StateGet => {
            reject_extra(args, &cmd_name)?;
            Ok(Command::Op(PaintOperation::State))
        }
        OperationId::Meta => {
            reject_extra(args, &cmd_name)?;
            Ok(Command::Version)
        }
        OperationId::OpenApiSpec => {
            reject_extra(args, &cmd_name)?;
            Ok(Command::OpenApi)
        }
        OperationId::UpdatesCheck => {
            reject_extra(args, &cmd_name)?;
            Ok(Command::UpdateCheck)
        }
        OperationId::CanvasPng => parse_canvas_png(spec, args),
        OperationId::CanvasNew => parse_canvas_new(spec, args).map(Command::Op),
        OperationId::CanvasOpen => parse_canvas_open(spec, args).map(Command::Op),
        OperationId::CanvasPlace => parse_canvas_place(spec, args).map(Command::Op),
        OperationId::CanvasSave => parse_canvas_save(spec, args).map(Command::Op),
        OperationId::CanvasResize => parse_canvas_resize(spec, args).map(Command::Op),
        OperationId::CanvasClear => parse_canvas_clear(spec, args).map(Command::Op),
        OperationId::DrawStroke => parse_draw_stroke(spec, args).map(Command::Op),
        OperationId::DrawShape => parse_draw_shape(spec, args).map(Command::Op),
        OperationId::DrawFill => parse_draw_fill(spec, args).map(Command::Op),
        OperationId::DrawText => parse_draw_text(spec, args).map(Command::Op),
        OperationId::DrawEyedropper => parse_draw_eyedropper(spec, args).map(Command::Op),
        OperationId::SelectionSet => parse_select_set(spec, args).map(Command::Op),
        OperationId::SelectionMove => parse_select_move(spec, args).map(Command::Op),
        OperationId::SelectionCommit => empty_op(args, &cmd_name, PaintOperation::SelectionCommit),
        OperationId::SelectionCancel => empty_op(args, &cmd_name, PaintOperation::SelectionCancel),
        OperationId::SelectionCut => empty_op(args, &cmd_name, PaintOperation::SelectionCut),
        OperationId::SelectionCopy => empty_op(args, &cmd_name, PaintOperation::SelectionCopy),
        OperationId::SelectionPaste => parse_select_paste(spec, args).map(Command::Op),
        OperationId::SelectionResize => parse_select_resize(spec, args).map(Command::Op),
        OperationId::SelectionDelete => empty_op(args, &cmd_name, PaintOperation::SelectionDelete),
        OperationId::SelectionCrop => empty_op(args, &cmd_name, PaintOperation::SelectionCrop),
        OperationId::TransformApply => parse_transform(spec, args).map(Command::Op),
        OperationId::HistoryUndo => parse_history_steps(spec, args)
            .map(|steps| Command::Op(PaintOperation::HistoryUndo { steps })),
        OperationId::HistoryRedo => parse_history_steps(spec, args)
            .map(|steps| Command::Op(PaintOperation::HistoryRedo { steps })),
        OperationId::ViewZoom => parse_view_zoom(spec, args).map(Command::Op),
    }
}

fn empty_op(args: &[String], cmd: &str, op: PaintOperation) -> Result<Command, CliUsageError> {
    reject_extra(args, cmd)?;
    Ok(Command::Op(op))
}

fn reject_extra(tail: &[String], cmd: &str) -> Result<(), CliUsageError> {
    if let Some(arg) = tail.first() {
        return Err(usage_err(format!(
            "Unexpected argument '{arg}' for '{cmd}'"
        )));
    }
    Ok(())
}

fn parse_u32_flag(raw: &str, flag: &str, min: u32, max: u32) -> Result<u32, CliUsageError> {
    let val = raw
        .parse::<u32>()
        .map_err(|_| usage_err(format!("{flag} must be an integer in {min}..={max}")))?;
    if val < min || val > max {
        return Err(usage_err(format!(
            "{flag} must be in {min}..={max}, got {val}"
        )));
    }
    Ok(val)
}

fn parse_i32_flag(raw: &str, flag: &str) -> Result<i32, CliUsageError> {
    raw.parse::<i32>()
        .map_err(|_| usage_err(format!("{flag} must be a 32-bit integer")))
}

fn parse_dim_flag(args: &[String], idx: &mut usize, flag: &str) -> Result<u32, CliUsageError> {
    parse_u32_flag(take_value(args, idx, flag)?, flag, 1, MAX_PNG_DIMENSION)
}

fn parse_point_str(raw: &str, flag: &str) -> Result<Point, CliUsageError> {
    let Some((xs, ys)) = raw.split_once(',') else {
        return Err(usage_err(format!("{flag} must be formatted as <x,y>")));
    };
    let x = parse_i32_flag(xs.trim(), flag)?;
    let y = parse_i32_flag(ys.trim(), flag)?;
    Ok(Point::new(x, y))
}

fn parse_optional_path(
    spec: &OperationSpec,
    args: &[String],
    cmd_name: &str,
) -> Result<Option<String>, CliUsageError> {
    let mut path = None;
    let mut idx = 0;
    while let Some(arg) = args.get(idx) {
        idx += 1;
        match field_name(spec, arg) {
            Some("path") => path = Some(take_value(args, &mut idx, arg)?.to_owned()),
            _ if !arg.starts_with('-') && path.is_none() => path = Some(arg.clone()),
            _ => {
                return Err(usage_err(format!(
                    "Unexpected argument '{arg}' for {cmd_name}"
                )));
            }
        }
    }
    Ok(path)
}

fn parse_canvas_new(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let (mut width, mut height, mut fill) = (None, None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("width") => width = Some(parse_dim_flag(args, &mut idx, flag)?),
            Some("height") => height = Some(parse_dim_flag(args, &mut idx, flag)?),
            Some("fill") => {
                fill = Some(parse_color_hex(take_value(args, &mut idx, flag)?, flag)?);
            }
            _ => {
                return Err(usage_err(format!("Unknown option '{flag}' for canvas new")));
            }
        }
    }
    Ok(PaintOperation::CanvasNew(CanvasSpec {
        width: width.ok_or_else(|| usage_err("canvas new requires --width"))?,
        height: height.ok_or_else(|| usage_err("canvas new requires --height"))?,
        fill,
    }))
}

fn parse_canvas_open(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let resolved = parse_optional_path(spec, args, "canvas open")?
        .ok_or_else(|| usage_err("canvas open requires --path <file.png>"))?;
    if resolved.is_empty() {
        return Err(usage_err("canvas open --path must not be empty"));
    }
    Ok(PaintOperation::CanvasOpen(resolved))
}

fn parse_canvas_place(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let (mut path, mut at, mut commit) = (None, None, false);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("path") => path = Some(take_value(args, &mut idx, flag)?.to_owned()),
            Some("at") => at = Some(parse_point_str(take_value(args, &mut idx, flag)?, flag)?),
            Some("commit") => commit = true,
            _ if !flag.starts_with('-') && path.is_none() => path = Some(flag.clone()),
            _ => {
                return Err(usage_err(format!(
                    "Unknown option '{flag}' for canvas place"
                )));
            }
        }
    }
    let resolved = path.ok_or_else(|| usage_err("canvas place requires --path <file.png>"))?;
    if resolved.is_empty() {
        return Err(usage_err("canvas place --path must not be empty"));
    }
    Ok(PaintOperation::CanvasPlace(CanvasPlaceSpec {
        path: resolved,
        at,
        commit,
    }))
}

fn parse_canvas_save(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let path = parse_optional_path(spec, args, "canvas save")?;
    if path.as_deref() == Some("") {
        return Err(usage_err("canvas save --path must not be empty"));
    }
    Ok(PaintOperation::CanvasSave(path))
}

fn parse_canvas_resize(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let (mut width, mut height, mut mode, mut fill) = (None, None, ResizeMode::Crop, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("width") => width = Some(parse_dim_flag(args, &mut idx, flag)?),
            Some("height") => height = Some(parse_dim_flag(args, &mut idx, flag)?),
            Some("mode") => {
                let raw = take_value(args, &mut idx, flag)?;
                mode = ResizeMode::from_wire(raw).ok_or_else(|| {
                    usage_err(format!("{flag} must be crop or stretch, got '{raw}'"))
                })?;
            }
            Some("fill") => {
                fill = Some(parse_color_hex(take_value(args, &mut idx, flag)?, flag)?);
            }
            _ => {
                return Err(usage_err(format!(
                    "Unknown option '{flag}' for canvas resize"
                )));
            }
        }
    }
    Ok(PaintOperation::CanvasResize(CanvasResizeSpec {
        width: width.ok_or_else(|| usage_err("canvas resize requires --width"))?,
        height: height.ok_or_else(|| usage_err("canvas resize requires --height"))?,
        mode,
        fill,
    }))
}

fn parse_canvas_clear(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let mut fill = None;
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("fill") => {
                fill = Some(parse_color_hex(take_value(args, &mut idx, flag)?, flag)?);
            }
            _ => {
                return Err(usage_err(format!(
                    "Unknown option '{flag}' for canvas clear"
                )));
            }
        }
    }
    Ok(PaintOperation::CanvasClear(fill))
}

fn parse_canvas_png(spec: &OperationSpec, args: &[String]) -> Result<Command, CliUsageError> {
    let mut out = None;
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("out") => out = Some(PathBuf::from(take_value(args, &mut idx, flag)?)),
            _ => {
                return Err(usage_err(format!("Unknown option '{flag}' for canvas png")));
            }
        }
    }
    Ok(Command::CanvasPng { out })
}

fn parse_points_spec(raw: &str) -> Result<Vec<Point>, CliUsageError> {
    let trimmed = raw.trim();
    if trimmed.starts_with('[') {
        let val: serde_json::Value = serde_json::from_str(trimmed)
            .map_err(|err| usage_err(format!("--points invalid JSON: {err}")))?;
        let arr = val
            .as_array()
            .ok_or_else(|| usage_err("--points must be an array"))?;
        let mut out = Vec::with_capacity(arr.len());
        for item in arr {
            if let Some(obj) = item.as_object() {
                let x = obj
                    .get("x")
                    .and_then(serde_json::Value::as_i64)
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or_else(|| usage_err("--points JSON object needs integer x"))?;
                let y = obj
                    .get("y")
                    .and_then(serde_json::Value::as_i64)
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or_else(|| usage_err("--points JSON object needs integer y"))?;
                out.push(Point::new(x, y));
            } else if let Some(pair) = item.as_array()
                && pair.len() == 2
            {
                let x = pair
                    .first()
                    .and_then(serde_json::Value::as_i64)
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or_else(|| usage_err("--points pair needs integer x"))?;
                let y = pair
                    .get(1)
                    .and_then(serde_json::Value::as_i64)
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or_else(|| usage_err("--points pair needs integer y"))?;
                out.push(Point::new(x, y));
            } else {
                return Err(usage_err("--points elements must be {x,y} or [x,y]"));
            }
        }
        return Ok(out);
    }
    trimmed
        .split(';')
        .filter(|seg| !seg.trim().is_empty())
        .map(|seg| parse_point_str(seg, "--points"))
        .collect()
}

fn parse_draw_stroke(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let (mut tool, mut color, mut size) = (StrokeTool::Pencil, None, 1_u16);
    let mut tip = BrushTip::Round;
    let mut points = Vec::new();
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("tool") => {
                let raw = take_value(args, &mut idx, flag)?;
                tool = StrokeTool::from_wire(raw).ok_or_else(|| {
                    usage_err(format!("{flag} must be pencil or eraser, got '{raw}'"))
                })?;
            }
            Some("color") => {
                color = Some(parse_color_hex(take_value(args, &mut idx, flag)?, flag)?);
            }
            Some("size") => {
                let val = parse_u32_flag(
                    take_value(args, &mut idx, flag)?,
                    flag,
                    MIN_BRUSH_SIZE,
                    MAX_BRUSH_SIZE,
                )?;
                size = u16::try_from(val).map_err(|_| usage_err("--size out of bounds"))?;
            }
            Some("tip") => {
                let raw = take_value(args, &mut idx, flag)?;
                tip = BrushTip::from_wire(raw).ok_or_else(|| {
                    usage_err(format!(
                        "{flag} must be round, square, pixel_1px, diamond, or dither, got '{raw}'"
                    ))
                })?;
            }
            Some("points") => {
                points.extend(parse_points_spec(take_value(args, &mut idx, flag)?)?);
            }
            _ if flag == "--point" => {
                points.push(parse_point_str(take_value(args, &mut idx, flag)?, flag)?);
            }
            _ => {
                return Err(usage_err(format!(
                    "Unknown option '{flag}' for draw stroke"
                )));
            }
        }
    }
    if points.is_empty() || points.len() > MAX_STROKE_POINTS {
        return Err(usage_err(format!(
            "draw stroke requires 1..={MAX_STROKE_POINTS} points (--point or --points)"
        )));
    }
    Ok(PaintOperation::DrawStroke(StrokeSpec {
        tool,
        color,
        size,
        tip,
        points,
    }))
}

fn parse_draw_shape(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let (mut kind, mut from, mut to, mut color) = (None, None, None, None);
    let (mut fill_mode, mut fill_color, mut thickness) = (FillMode::Outline, None, 1_u16);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("kind") => {
                let raw = take_value(args, &mut idx, flag)?;
                kind = Some(ShapeKind::from_wire(raw).ok_or_else(|| {
                    usage_err(format!(
                        "{flag} must be line, rect, or ellipse, got '{raw}'"
                    ))
                })?);
            }
            Some("from") => {
                from = Some(parse_point_str(take_value(args, &mut idx, flag)?, flag)?);
            }
            Some("to") => to = Some(parse_point_str(take_value(args, &mut idx, flag)?, flag)?),
            Some("color") => {
                color = Some(parse_color_hex(take_value(args, &mut idx, flag)?, flag)?);
            }
            Some("fill_mode") => {
                let raw = take_value(args, &mut idx, flag)?;
                fill_mode = FillMode::from_wire(raw).ok_or_else(|| {
                    usage_err(format!(
                        "{flag} must be outline, filled, or both, got '{raw}'"
                    ))
                })?;
            }
            Some("fill_color") => {
                fill_color = Some(parse_color_hex(take_value(args, &mut idx, flag)?, flag)?);
            }
            Some("thickness") => {
                let val = parse_u32_flag(
                    take_value(args, &mut idx, flag)?,
                    flag,
                    MIN_BRUSH_SIZE,
                    MAX_BRUSH_SIZE,
                )?;
                thickness =
                    u16::try_from(val).map_err(|_| usage_err("--thickness out of bounds"))?;
            }
            _ => {
                return Err(usage_err(format!("Unknown option '{flag}' for draw shape")));
            }
        }
    }
    Ok(PaintOperation::DrawShape(ShapeSpec {
        kind: kind.ok_or_else(|| usage_err("draw shape requires --kind"))?,
        from: from.ok_or_else(|| usage_err("draw shape requires --from <x,y>"))?,
        to: to.ok_or_else(|| usage_err("draw shape requires --to <x,y>"))?,
        color,
        fill_mode,
        fill_color,
        thickness,
    }))
}

fn parse_draw_fill(spec: &OperationSpec, args: &[String]) -> Result<PaintOperation, CliUsageError> {
    let (mut x, mut y, mut color) = (None, None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("x") => x = Some(parse_i32_flag(take_value(args, &mut idx, flag)?, flag)?),
            Some("y") => y = Some(parse_i32_flag(take_value(args, &mut idx, flag)?, flag)?),
            Some("color") => {
                color = Some(parse_color_hex(take_value(args, &mut idx, flag)?, flag)?);
            }
            _ => return Err(usage_err(format!("Unknown option '{flag}' for draw fill"))),
        }
    }
    Ok(PaintOperation::DrawFill(DrawFillSpec {
        x: x.ok_or_else(|| usage_err("draw fill requires --x"))?,
        y: y.ok_or_else(|| usage_err("draw fill requires --y"))?,
        color,
    }))
}

fn parse_draw_text(spec: &OperationSpec, args: &[String]) -> Result<PaintOperation, CliUsageError> {
    let (mut x, mut y, mut text, mut scale, mut color) =
        (None, None, None, DEFAULT_TEXT_SCALE, None);
    let mut align = TextAlign::Left;
    let mut outline_width = 0_u32;
    let mut outline_color = None;
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("x") => x = Some(parse_i32_flag(take_value(args, &mut idx, flag)?, flag)?),
            Some("y") => y = Some(parse_i32_flag(take_value(args, &mut idx, flag)?, flag)?),
            Some("text") => text = Some(take_value(args, &mut idx, flag)?.to_owned()),
            Some("scale") => {
                scale = parse_u32_flag(
                    take_value(args, &mut idx, flag)?,
                    flag,
                    MIN_TEXT_SCALE,
                    MAX_TEXT_SCALE,
                )?;
            }
            Some("color") => {
                color = Some(parse_color_hex(take_value(args, &mut idx, flag)?, flag)?);
            }
            Some("align") => {
                let raw = take_value(args, &mut idx, flag)?;
                align = TextAlign::from_wire(raw).ok_or_else(|| {
                    usage_err(format!(
                        "Invalid {flag} '{raw}'; expected left, center, or right"
                    ))
                })?;
            }
            Some("outline_width") => {
                outline_width = parse_u32_flag(
                    take_value(args, &mut idx, flag)?,
                    flag,
                    0,
                    MAX_OUTLINE_WIDTH,
                )?;
            }
            Some("outline_color") => {
                outline_color = Some(parse_color_hex(take_value(args, &mut idx, flag)?, flag)?);
            }
            _ => return Err(usage_err(format!("Unknown option '{flag}' for draw text"))),
        }
    }
    let resolved_text = text.ok_or_else(|| usage_err("draw text requires --text"))?;
    let char_count = resolved_text.chars().count();
    if char_count == 0 || char_count > MAX_TEXT_CHARS {
        return Err(usage_err(format!(
            "--text length must be 1..={MAX_TEXT_CHARS}"
        )));
    }
    Ok(PaintOperation::DrawText(TextSpec {
        x: x.ok_or_else(|| usage_err("draw text requires --x"))?,
        y: y.ok_or_else(|| usage_err("draw text requires --y"))?,
        text: resolved_text,
        scale,
        color,
        align,
        outline_width,
        outline_color,
    }))
}

fn parse_draw_eyedropper(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let (mut x, mut y, mut slot) = (None, None, ColorSlot::Primary);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("x") => x = Some(parse_i32_flag(take_value(args, &mut idx, flag)?, flag)?),
            Some("y") => y = Some(parse_i32_flag(take_value(args, &mut idx, flag)?, flag)?),
            Some("slot") => {
                let raw = take_value(args, &mut idx, flag)?;
                slot = ColorSlot::from_wire(raw).ok_or_else(|| {
                    usage_err(format!("{flag} must be primary or secondary, got '{raw}'"))
                })?;
            }
            _ => {
                return Err(usage_err(format!(
                    "Unknown option '{flag}' for draw eyedropper"
                )));
            }
        }
    }
    Ok(PaintOperation::DrawEyedropper(EyedropperSpec {
        x: x.ok_or_else(|| usage_err("draw eyedropper requires --x"))?,
        y: y.ok_or_else(|| usage_err("draw eyedropper requires --y"))?,
        slot,
    }))
}

fn parse_select_set(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let (mut x, mut y, mut width, mut height) = (None, None, None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("x") => x = Some(parse_i32_flag(take_value(args, &mut idx, flag)?, flag)?),
            Some("y") => y = Some(parse_i32_flag(take_value(args, &mut idx, flag)?, flag)?),
            Some("width") => {
                width = Some(parse_u32_flag(
                    take_value(args, &mut idx, flag)?,
                    flag,
                    1,
                    u32::MAX,
                )?);
            }
            Some("height") => {
                height = Some(parse_u32_flag(
                    take_value(args, &mut idx, flag)?,
                    flag,
                    1,
                    u32::MAX,
                )?);
            }
            _ => {
                return Err(usage_err(format!("Unknown option '{flag}' for select set")));
            }
        }
    }
    Ok(PaintOperation::SelectionSet {
        x: x.ok_or_else(|| usage_err("select set requires --x"))?,
        y: y.ok_or_else(|| usage_err("select set requires --y"))?,
        width: width.ok_or_else(|| usage_err("select set requires --width"))?,
        height: height.ok_or_else(|| usage_err("select set requires --height"))?,
    })
}

fn parse_select_move(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let (mut dx, mut dy) = (None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("dx") => dx = Some(parse_i32_flag(take_value(args, &mut idx, flag)?, flag)?),
            Some("dy") => dy = Some(parse_i32_flag(take_value(args, &mut idx, flag)?, flag)?),
            _ => {
                return Err(usage_err(format!(
                    "Unknown option '{flag}' for select move"
                )));
            }
        }
    }
    Ok(PaintOperation::SelectionMove {
        dx: dx.ok_or_else(|| usage_err("select move requires --dx"))?,
        dy: dy.ok_or_else(|| usage_err("select move requires --dy"))?,
    })
}

fn parse_select_paste(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let (mut at, mut width, mut height, mut alpha) = (None, None, None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("at") => at = Some(parse_point_str(take_value(args, &mut idx, flag)?, flag)?),
            Some("width") => width = Some(parse_dim_flag(args, &mut idx, flag)?),
            Some("height") => height = Some(parse_dim_flag(args, &mut idx, flag)?),
            Some("alpha") => alpha = Some(true),
            _ => {
                return Err(usage_err(format!(
                    "Unknown option '{flag}' for select paste"
                )));
            }
        }
    }
    if spec
        .missing_dependency(|k| match k {
            "width" => width.is_some(),
            "height" => height.is_some(),
            _ => false,
        })
        .is_some()
    {
        return Err(usage_err(
            "select paste requires both --width and --height together",
        ));
    }
    Ok(PaintOperation::SelectionPaste {
        at,
        size: width.zip(height),
        alpha,
    })
}

fn parse_select_resize(
    spec: &OperationSpec,
    args: &[String],
) -> Result<PaintOperation, CliUsageError> {
    let (mut width, mut height) = (None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("width") => width = Some(parse_dim_flag(args, &mut idx, flag)?),
            Some("height") => height = Some(parse_dim_flag(args, &mut idx, flag)?),
            _ => {
                return Err(usage_err(format!(
                    "Unknown option '{flag}' for select resize"
                )));
            }
        }
    }
    Ok(PaintOperation::SelectionResize {
        width: width.ok_or_else(|| usage_err("select resize requires --width"))?,
        height: height.ok_or_else(|| usage_err("select resize requires --height"))?,
    })
}

fn parse_transform(spec: &OperationSpec, args: &[String]) -> Result<PaintOperation, CliUsageError> {
    let (mut op, mut target) = (None, TransformTarget::Auto);
    let mut idx = 0;
    while let Some(arg) = args.get(idx) {
        idx += 1;
        match field_name(spec, arg) {
            Some("operation") => {
                let raw = take_value(args, &mut idx, arg)?;
                op =
                    Some(ImageTransform::from_wire_or_kebab(raw).ok_or_else(|| {
                        usage_err(format!("Unknown transform operation '{raw}'"))
                    })?);
            }
            Some("target") => {
                let raw = take_value(args, &mut idx, arg)?;
                target = TransformTarget::from_wire(raw).ok_or_else(|| {
                    usage_err(format!(
                        "{arg} must be auto, selection, or canvas, got '{raw}'"
                    ))
                })?;
            }
            _ if !arg.starts_with('-') && op.is_none() => {
                op =
                    Some(ImageTransform::from_wire_or_kebab(arg).ok_or_else(|| {
                        usage_err(format!("Unknown transform operation '{arg}'"))
                    })?);
            }
            _ => {
                return Err(usage_err(format!("Unknown argument '{arg}' for transform")));
            }
        }
    }
    Ok(PaintOperation::Transform {
        operation: op.ok_or_else(|| usage_err("transform requires an operation"))?,
        target,
    })
}

fn parse_history_steps(spec: &OperationSpec, args: &[String]) -> Result<u32, CliUsageError> {
    let cmd_name = spec.cli_command.join(" ");
    let mut steps = 1_u32;
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("steps") => {
                steps = parse_u32_flag(
                    take_value(args, &mut idx, flag)?,
                    flag,
                    MIN_HISTORY_STEPS,
                    MAX_HISTORY_STEPS,
                )?;
            }
            _ => {
                return Err(usage_err(format!("Unknown option '{flag}' for {cmd_name}")));
            }
        }
    }
    Ok(steps)
}

fn parse_view_zoom(spec: &OperationSpec, args: &[String]) -> Result<PaintOperation, CliUsageError> {
    let (mut factor, mut step) = (None, None);
    let min_zoom = f64::from(MIN_ZOOM);
    let max_zoom = f64::from(MAX_ZOOM);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match field_name(spec, flag) {
            Some("factor") => {
                let raw = take_value(args, &mut idx, flag)?;
                let parsed = raw.parse::<f64>().map_err(|_| {
                    usage_err(format!(
                        "{flag} must be a number in {MIN_ZOOM}..={MAX_ZOOM:.1}"
                    ))
                })?;
                if !parsed.is_finite() || !(min_zoom..=max_zoom).contains(&parsed) {
                    return Err(usage_err(format!(
                        "{flag} must be in {MIN_ZOOM}..={MAX_ZOOM:.1}"
                    )));
                }
                factor = Some(parsed);
            }
            Some("step") => {
                let raw = take_value(args, &mut idx, flag)?;
                step = Some(ZoomStep::from_wire(raw).ok_or_else(|| {
                    usage_err(format!("{flag} must be in, out, or reset, got '{raw}'"))
                })?);
            }
            _ => return Err(usage_err(format!("Unknown option '{flag}' for view zoom"))),
        }
    }
    if !spec.satisfies_one_of(|k| match k {
        "factor" => factor.is_some(),
        "step" => step.is_some(),
        _ => false,
    }) {
        return Err(usage_err(
            "view zoom requires exactly one of --factor or --step",
        ));
    }
    let action = match (factor, step) {
        (Some(f), None) => ZoomAction::Factor(f),
        (None, Some(s)) => ZoomAction::Step(s),
        _ => {
            return Err(usage_err(
                "view zoom requires exactly one of --factor or --step",
            ));
        }
    };
    Ok(PaintOperation::ViewZoom { action })
}
