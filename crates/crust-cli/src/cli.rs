//! Command-line argument parsing and validation for `crust-cli`.

use std::fmt;
use std::path::PathBuf;

use crust_core::{Color, ImageTransform, MAX_PNG_DIMENSION, Point};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum ResizeMode {
    Crop,
    Stretch,
}

impl ResizeMode {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Crop => "crop",
            Self::Stretch => "stretch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum StrokeTool {
    Pencil,
    Eraser,
}

impl StrokeTool {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Pencil => "pencil",
            Self::Eraser => "eraser",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum ShapeKind {
    Line,
    Rect,
    Ellipse,
}

impl ShapeKind {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Rect => "rect",
            Self::Ellipse => "ellipse",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum FillMode {
    Outline,
    Filled,
    Both,
}

impl FillMode {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Outline => "outline",
            Self::Filled => "filled",
            Self::Both => "both",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum ColorSlot {
    Primary,
    Secondary,
}

impl ColorSlot {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Secondary => "secondary",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum TransformTarget {
    Auto,
    Selection,
    Canvas,
}

impl TransformTarget {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Selection => "selection",
            Self::Canvas => "canvas",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum ZoomStep {
    In,
    Out,
    Reset,
}

impl ZoomStep {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
            Self::Reset => "reset",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) struct CanvasSpec {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fill: Option<Color>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) struct StrokeSpec {
    pub(crate) tool: StrokeTool,
    pub(crate) color: Option<Color>,
    pub(crate) size: u16,
    pub(crate) tip: crust_core::BrushTip,
    pub(crate) points: Vec<Point>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) struct ShapeSpec {
    pub(crate) kind: ShapeKind,
    pub(crate) from: Point,
    pub(crate) to: Point,
    pub(crate) color: Option<Color>,
    pub(crate) fill_mode: FillMode,
    pub(crate) fill_color: Option<Color>,
    pub(crate) thickness: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) struct TextSpec {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) text: String,
    pub(crate) scale: u32,
    pub(crate) color: Option<Color>,
    pub(crate) align: crust_core::TextAlign,
    pub(crate) outline_width: u32,
    pub(crate) outline_color: Option<Color>,
}

#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum Command {
    Help,
    VersionFlag,
    Health,
    State,
    Version,
    UpdateCheck,
    OpenApi,
    CanvasNew(CanvasSpec),
    CanvasOpen(String),
    CanvasPlace {
        path: String,
        at: Option<Point>,
        commit: bool,
    },
    CanvasSave(Option<String>),
    CanvasResize {
        width: u32,
        height: u32,
        mode: ResizeMode,
        fill: Option<Color>,
    },
    CanvasClear(Option<Color>),
    CanvasPng {
        out: Option<PathBuf>,
    },
    DrawStroke(StrokeSpec),
    DrawShape(ShapeSpec),
    DrawFill {
        x: i32,
        y: i32,
        color: Option<Color>,
    },
    DrawText(TextSpec),
    DrawEyedropper {
        x: i32,
        y: i32,
        slot: ColorSlot,
    },
    SelectSet {
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
    SelectMove {
        dx: i32,
        dy: i32,
    },
    SelectCommit,
    SelectCancel,
    SelectCut,
    SelectCopy,
    SelectPaste {
        at: Option<Point>,
        width: Option<u32>,
        height: Option<u32>,
        alpha: bool,
    },
    SelectResize {
        width: u32,
        height: u32,
    },
    SelectDelete,
    SelectCrop,
    Transform {
        operation: ImageTransform,
        target: TransformTarget,
    },
    HistoryUndo {
        steps: u32,
    },
    HistoryRedo {
        steps: u32,
    },
    ViewZoomFactor {
        factor: f64,
    },
    ViewZoomStep {
        step: ZoomStep,
    },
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
            "--file" => {
                let p = take_value(args, &mut idx, "--file")?;
                opts.file = Some(PathBuf::from(p));
            }
            "--session" => {
                let p = take_value(args, &mut idx, "--session")?;
                opts.session = Some(PathBuf::from(p));
            }
            "--url" => {
                let u = take_value(args, &mut idx, "--url")?;
                opts.url = Some(u.to_owned());
            }
            "--token" => {
                let t = take_value(args, &mut idx, "--token")?;
                opts.token = Some(t.to_owned());
            }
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
    let tail = rest.get(1..).unwrap_or_default();
    let command = match first {
        "health" => {
            reject_extra(tail, "health")?;
            Command::Health
        }
        "state" => {
            reject_extra(tail, "state")?;
            Command::State
        }
        "version" => {
            reject_extra(tail, "version")?;
            Command::Version
        }
        "openapi" => {
            reject_extra(tail, "openapi")?;
            Command::OpenApi
        }
        "update" => parse_update(tail)?,
        "canvas" => parse_canvas(tail)?,
        "draw" => parse_draw(tail)?,
        "select" => parse_select(tail)?,
        "transform" => parse_transform(tail)?,
        "history" => parse_history(tail)?,
        "view" => parse_view(tail)?,
        other => return Err(usage_err(format!("Unknown command '{other}'"))),
    };

    Ok(ParsedCli { opts, command })
}

fn reject_extra(tail: &[String], cmd: &str) -> Result<(), CliUsageError> {
    if let Some(arg) = tail.first() {
        return Err(usage_err(format!(
            "Unexpected argument '{arg}' for '{cmd}'"
        )));
    }
    Ok(())
}

fn parse_update(args: &[String]) -> Result<Command, CliUsageError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(usage_err("Usage: crust-cli update check"));
    };
    if sub != "check" {
        return Err(usage_err(format!("Unknown update subcommand '{sub}'")));
    }
    reject_extra(args.get(1..).unwrap_or_default(), "update check")?;
    Ok(Command::UpdateCheck)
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

fn parse_point_str(raw: &str, flag: &str) -> Result<Point, CliUsageError> {
    let Some((xs, ys)) = raw.split_once(',') else {
        return Err(usage_err(format!("{flag} must be formatted as <x,y>")));
    };
    let x = parse_i32_flag(xs.trim(), flag)?;
    let y = parse_i32_flag(ys.trim(), flag)?;
    Ok(Point::new(x, y))
}

fn parse_canvas(args: &[String]) -> Result<Command, CliUsageError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(usage_err(
            "Usage: crust-cli canvas <new|open|place|save|resize|clear|png>",
        ));
    };
    let rest = args.get(1..).unwrap_or_default();
    match sub {
        "new" => parse_canvas_new(rest),
        "open" => parse_canvas_open(rest),
        "place" => parse_canvas_place(rest),
        "save" => parse_canvas_save(rest),
        "resize" => parse_canvas_resize(rest),
        "clear" => parse_canvas_clear(rest),
        "png" => parse_canvas_png(rest),
        _ => Err(usage_err(format!("Unknown canvas subcommand '{sub}'"))),
    }
}

fn parse_dim_flag(args: &[String], idx: &mut usize, flag: &str) -> Result<u32, CliUsageError> {
    parse_u32_flag(take_value(args, idx, flag)?, flag, 1, MAX_PNG_DIMENSION)
}

fn parse_optional_path(args: &[String], cmd_name: &str) -> Result<Option<String>, CliUsageError> {
    let mut path = None;
    let mut idx = 0;
    while let Some(arg) = args.get(idx) {
        idx += 1;
        match arg.as_str() {
            "--path" => path = Some(take_value(args, &mut idx, "--path")?.to_owned()),
            other if !other.starts_with('-') && path.is_none() => path = Some(other.to_owned()),
            other => {
                return Err(usage_err(format!(
                    "Unexpected argument '{other}' for {cmd_name}"
                )));
            }
        }
    }
    Ok(path)
}

fn parse_canvas_new(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut width, mut height, mut fill) = (None, None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--width" => width = Some(parse_dim_flag(args, &mut idx, "--width")?),
            "--height" => height = Some(parse_dim_flag(args, &mut idx, "--height")?),
            "--fill" => {
                fill = Some(parse_color_hex(
                    take_value(args, &mut idx, "--fill")?,
                    "--fill",
                )?);
            }
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for canvas new"
                )));
            }
        }
    }
    Ok(Command::CanvasNew(CanvasSpec {
        width: width.ok_or_else(|| usage_err("canvas new requires --width"))?,
        height: height.ok_or_else(|| usage_err("canvas new requires --height"))?,
        fill,
    }))
}

fn parse_canvas_open(args: &[String]) -> Result<Command, CliUsageError> {
    let resolved = parse_optional_path(args, "canvas open")?
        .ok_or_else(|| usage_err("canvas open requires --path <file.png>"))?;
    if resolved.is_empty() {
        return Err(usage_err("canvas open --path must not be empty"));
    }
    Ok(Command::CanvasOpen(resolved))
}

fn parse_canvas_place(args: &[String]) -> Result<Command, CliUsageError> {
    let mut path = None;
    let mut at = None;
    let mut commit = false;
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--path" => path = Some(take_value(args, &mut idx, "--path")?.to_owned()),
            "--at" => {
                at = Some(parse_point_str(
                    take_value(args, &mut idx, "--at")?,
                    "--at",
                )?);
            }
            "--commit" => commit = true,
            other if !other.starts_with('-') && path.is_none() => path = Some(other.to_owned()),
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for canvas place"
                )));
            }
        }
    }
    let resolved = path.ok_or_else(|| usage_err("canvas place requires --path <file.png>"))?;
    if resolved.is_empty() {
        return Err(usage_err("canvas place --path must not be empty"));
    }
    Ok(Command::CanvasPlace {
        path: resolved,
        at,
        commit,
    })
}

fn parse_canvas_save(args: &[String]) -> Result<Command, CliUsageError> {
    let path = parse_optional_path(args, "canvas save")?;
    if path.as_deref() == Some("") {
        return Err(usage_err("canvas save --path must not be empty"));
    }
    Ok(Command::CanvasSave(path))
}

fn parse_canvas_resize(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut width, mut height, mut mode, mut fill) = (None, None, ResizeMode::Crop, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--width" => width = Some(parse_dim_flag(args, &mut idx, "--width")?),
            "--height" => height = Some(parse_dim_flag(args, &mut idx, "--height")?),
            "--mode" => {
                mode = match take_value(args, &mut idx, "--mode")? {
                    "crop" => ResizeMode::Crop,
                    "stretch" => ResizeMode::Stretch,
                    other => {
                        return Err(usage_err(format!(
                            "--mode must be crop or stretch, got '{other}'"
                        )));
                    }
                };
            }
            "--fill" => {
                fill = Some(parse_color_hex(
                    take_value(args, &mut idx, "--fill")?,
                    "--fill",
                )?);
            }
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for canvas resize"
                )));
            }
        }
    }
    Ok(Command::CanvasResize {
        width: width.ok_or_else(|| usage_err("canvas resize requires --width"))?,
        height: height.ok_or_else(|| usage_err("canvas resize requires --height"))?,
        mode,
        fill,
    })
}

fn parse_canvas_clear(args: &[String]) -> Result<Command, CliUsageError> {
    let mut fill = None;
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--fill" => {
                fill = Some(parse_color_hex(
                    take_value(args, &mut idx, "--fill")?,
                    "--fill",
                )?);
            }
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for canvas clear"
                )));
            }
        }
    }
    Ok(Command::CanvasClear(fill))
}

fn parse_canvas_png(args: &[String]) -> Result<Command, CliUsageError> {
    let mut out = None;
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(take_value(args, &mut idx, "--out")?)),
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for canvas png"
                )));
            }
        }
    }
    Ok(Command::CanvasPng { out })
}

fn parse_draw(args: &[String]) -> Result<Command, CliUsageError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(usage_err(
            "Usage: crust-cli draw <stroke|shape|fill|text|eyedropper>",
        ));
    };
    let rest = args.get(1..).unwrap_or_default();
    match sub {
        "stroke" => parse_draw_stroke(rest),
        "shape" => parse_draw_shape(rest),
        "fill" => parse_draw_fill(rest),
        "text" => parse_draw_text(rest),
        "eyedropper" => parse_draw_eyedropper(rest),
        _ => Err(usage_err(format!("Unknown draw subcommand '{sub}'"))),
    }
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

fn parse_draw_stroke(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut tool, mut color, mut size) = (StrokeTool::Pencil, None, 1_u16);
    let mut tip = crust_core::BrushTip::Round;
    let mut points = Vec::new();
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--tool" => {
                tool = match take_value(args, &mut idx, "--tool")? {
                    "pencil" => StrokeTool::Pencil,
                    "eraser" => StrokeTool::Eraser,
                    other => {
                        return Err(usage_err(format!(
                            "--tool must be pencil or eraser, got '{other}'"
                        )));
                    }
                };
            }
            "--color" => {
                color = Some(parse_color_hex(
                    take_value(args, &mut idx, "--color")?,
                    "--color",
                )?);
            }
            "--size" => {
                let val = parse_u32_flag(take_value(args, &mut idx, "--size")?, "--size", 1, 64)?;
                size = u16::try_from(val).map_err(|_| usage_err("--size out of bounds"))?;
            }
            "--tip" => {
                let raw = take_value(args, &mut idx, "--tip")?;
                tip = crust_core::BrushTip::from_wire(raw).ok_or_else(|| {
                    usage_err(format!(
                        "--tip must be round, square, pixel_1px, diamond, or dither, got '{raw}'"
                    ))
                })?;
            }
            "--point" => points.push(parse_point_str(
                take_value(args, &mut idx, "--point")?,
                "--point",
            )?),
            "--points" => {
                points.extend(parse_points_spec(take_value(args, &mut idx, "--points")?)?);
            }
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for draw stroke"
                )));
            }
        }
    }
    if points.is_empty() || points.len() > 10_000 {
        return Err(usage_err(
            "draw stroke requires 1..=10000 points (--point or --points)",
        ));
    }
    Ok(Command::DrawStroke(StrokeSpec {
        tool,
        color,
        size,
        tip,
        points,
    }))
}

fn parse_draw_shape(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut kind, mut from, mut to, mut color) = (None, None, None, None);
    let (mut fill_mode, mut fill_color, mut thickness) = (FillMode::Outline, None, 1_u16);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--kind" => {
                kind = Some(match take_value(args, &mut idx, "--kind")? {
                    "line" => ShapeKind::Line,
                    "rect" => ShapeKind::Rect,
                    "ellipse" => ShapeKind::Ellipse,
                    other => {
                        return Err(usage_err(format!(
                            "--kind must be line, rect, or ellipse, got '{other}'"
                        )));
                    }
                });
            }
            "--from" => {
                from = Some(parse_point_str(
                    take_value(args, &mut idx, "--from")?,
                    "--from",
                )?);
            }
            "--to" => {
                to = Some(parse_point_str(
                    take_value(args, &mut idx, "--to")?,
                    "--to",
                )?);
            }
            "--color" => {
                color = Some(parse_color_hex(
                    take_value(args, &mut idx, "--color")?,
                    "--color",
                )?);
            }
            "--fill-mode" => {
                fill_mode = match take_value(args, &mut idx, "--fill-mode")? {
                    "outline" => FillMode::Outline,
                    "filled" => FillMode::Filled,
                    "both" => FillMode::Both,
                    other => {
                        return Err(usage_err(format!(
                            "--fill-mode must be outline, filled, or both, got '{other}'"
                        )));
                    }
                };
            }
            "--fill-color" => {
                fill_color = Some(parse_color_hex(
                    take_value(args, &mut idx, "--fill-color")?,
                    "--fill-color",
                )?);
            }
            "--thickness" => {
                let val = parse_u32_flag(
                    take_value(args, &mut idx, "--thickness")?,
                    "--thickness",
                    1,
                    64,
                )?;
                thickness =
                    u16::try_from(val).map_err(|_| usage_err("--thickness out of bounds"))?;
            }
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for draw shape"
                )));
            }
        }
    }
    Ok(Command::DrawShape(ShapeSpec {
        kind: kind.ok_or_else(|| usage_err("draw shape requires --kind"))?,
        from: from.ok_or_else(|| usage_err("draw shape requires --from <x,y>"))?,
        to: to.ok_or_else(|| usage_err("draw shape requires --to <x,y>"))?,
        color,
        fill_mode,
        fill_color,
        thickness,
    }))
}

fn parse_draw_fill(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut x, mut y, mut color) = (None, None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--x" => x = Some(parse_i32_flag(take_value(args, &mut idx, "--x")?, "--x")?),
            "--y" => y = Some(parse_i32_flag(take_value(args, &mut idx, "--y")?, "--y")?),
            "--color" => {
                color = Some(parse_color_hex(
                    take_value(args, &mut idx, "--color")?,
                    "--color",
                )?);
            }
            other => return Err(usage_err(format!("Unknown option '{other}' for draw fill"))),
        }
    }
    Ok(Command::DrawFill {
        x: x.ok_or_else(|| usage_err("draw fill requires --x"))?,
        y: y.ok_or_else(|| usage_err("draw fill requires --y"))?,
        color,
    })
}

fn parse_draw_text(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut x, mut y, mut text, mut scale, mut color) = (None, None, None, 2_u32, None);
    let mut align = crust_core::TextAlign::Left;
    let mut outline_width = 0_u32;
    let mut outline_color = None;
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--x" => x = Some(parse_i32_flag(take_value(args, &mut idx, "--x")?, "--x")?),
            "--y" => y = Some(parse_i32_flag(take_value(args, &mut idx, "--y")?, "--y")?),
            "--text" => text = Some(take_value(args, &mut idx, "--text")?.to_owned()),
            "--scale" => {
                scale = parse_u32_flag(take_value(args, &mut idx, "--scale")?, "--scale", 1, 16)?;
            }
            "--color" => {
                color = Some(parse_color_hex(
                    take_value(args, &mut idx, "--color")?,
                    "--color",
                )?);
            }
            "--align" => {
                let raw = take_value(args, &mut idx, "--align")?;
                align = crust_core::TextAlign::from_wire(raw).ok_or_else(|| {
                    usage_err(format!(
                        "Invalid --align '{raw}'; expected left, center, or right"
                    ))
                })?;
            }
            "--outline-width" => {
                outline_width = parse_u32_flag(
                    take_value(args, &mut idx, "--outline-width")?,
                    "--outline-width",
                    0,
                    crust_core::MAX_OUTLINE_WIDTH,
                )?;
            }
            "--outline-color" => {
                outline_color = Some(parse_color_hex(
                    take_value(args, &mut idx, "--outline-color")?,
                    "--outline-color",
                )?);
            }
            other => return Err(usage_err(format!("Unknown option '{other}' for draw text"))),
        }
    }
    let resolved_text = text.ok_or_else(|| usage_err("draw text requires --text"))?;
    let char_count = resolved_text.chars().count();
    if char_count == 0 || char_count > 4096 {
        return Err(usage_err("--text length must be 1..=4096"));
    }
    Ok(Command::DrawText(TextSpec {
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

fn parse_draw_eyedropper(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut x, mut y, mut slot) = (None, None, ColorSlot::Primary);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--x" => x = Some(parse_i32_flag(take_value(args, &mut idx, "--x")?, "--x")?),
            "--y" => y = Some(parse_i32_flag(take_value(args, &mut idx, "--y")?, "--y")?),
            "--slot" => {
                slot = match take_value(args, &mut idx, "--slot")? {
                    "primary" => ColorSlot::Primary,
                    "secondary" => ColorSlot::Secondary,
                    other => {
                        return Err(usage_err(format!(
                            "--slot must be primary or secondary, got '{other}'"
                        )));
                    }
                };
            }
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for draw eyedropper"
                )));
            }
        }
    }
    Ok(Command::DrawEyedropper {
        x: x.ok_or_else(|| usage_err("draw eyedropper requires --x"))?,
        y: y.ok_or_else(|| usage_err("draw eyedropper requires --y"))?,
        slot,
    })
}

fn parse_select(args: &[String]) -> Result<Command, CliUsageError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(usage_err(
            "Usage: crust-cli select <set|move|commit|cancel|cut|copy|paste|delete|crop>",
        ));
    };
    let rest = args.get(1..).unwrap_or_default();
    match sub {
        "set" => parse_select_set(rest),
        "move" => parse_select_move(rest),
        "commit" => {
            reject_extra(rest, "select commit")?;
            Ok(Command::SelectCommit)
        }
        "cancel" => {
            reject_extra(rest, "select cancel")?;
            Ok(Command::SelectCancel)
        }
        "cut" => {
            reject_extra(rest, "select cut")?;
            Ok(Command::SelectCut)
        }
        "copy" => {
            reject_extra(rest, "select copy")?;
            Ok(Command::SelectCopy)
        }
        "paste" => parse_select_paste(rest),
        "resize" => parse_select_resize(rest),
        "delete" => {
            reject_extra(rest, "select delete")?;
            Ok(Command::SelectDelete)
        }
        "crop" => {
            reject_extra(rest, "select crop")?;
            Ok(Command::SelectCrop)
        }
        _ => Err(usage_err(format!("Unknown select subcommand '{sub}'"))),
    }
}

fn parse_select_set(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut x, mut y, mut width, mut height) = (None, None, None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--x" => x = Some(parse_i32_flag(take_value(args, &mut idx, "--x")?, "--x")?),
            "--y" => y = Some(parse_i32_flag(take_value(args, &mut idx, "--y")?, "--y")?),
            "--width" => {
                width = Some(parse_u32_flag(
                    take_value(args, &mut idx, "--width")?,
                    "--width",
                    1,
                    u32::MAX,
                )?);
            }
            "--height" => {
                height = Some(parse_u32_flag(
                    take_value(args, &mut idx, "--height")?,
                    "--height",
                    1,
                    u32::MAX,
                )?);
            }
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for select set"
                )));
            }
        }
    }
    Ok(Command::SelectSet {
        x: x.ok_or_else(|| usage_err("select set requires --x"))?,
        y: y.ok_or_else(|| usage_err("select set requires --y"))?,
        width: width.ok_or_else(|| usage_err("select set requires --width"))?,
        height: height.ok_or_else(|| usage_err("select set requires --height"))?,
    })
}

fn parse_select_move(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut dx, mut dy) = (None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--dx" => dx = Some(parse_i32_flag(take_value(args, &mut idx, "--dx")?, "--dx")?),
            "--dy" => dy = Some(parse_i32_flag(take_value(args, &mut idx, "--dy")?, "--dy")?),
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for select move"
                )));
            }
        }
    }
    Ok(Command::SelectMove {
        dx: dx.ok_or_else(|| usage_err("select move requires --dx"))?,
        dy: dy.ok_or_else(|| usage_err("select move requires --dy"))?,
    })
}

fn parse_select_paste(args: &[String]) -> Result<Command, CliUsageError> {
    let mut at = None;
    let mut width = None;
    let mut height = None;
    let mut alpha = false;
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--at" => {
                at = Some(parse_point_str(
                    take_value(args, &mut idx, "--at")?,
                    "--at",
                )?);
            }
            "--width" => width = Some(parse_dim_flag(args, &mut idx, "--width")?),
            "--height" => height = Some(parse_dim_flag(args, &mut idx, "--height")?),
            "--alpha" => alpha = true,
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for select paste"
                )));
            }
        }
    }
    if width.is_some() != height.is_some() {
        return Err(usage_err(
            "select paste requires both --width and --height together",
        ));
    }
    Ok(Command::SelectPaste {
        at,
        width,
        height,
        alpha,
    })
}

fn parse_select_resize(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut width, mut height) = (None, None);
    let mut idx = 0;
    while let Some(flag) = args.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--width" => width = Some(parse_dim_flag(args, &mut idx, "--width")?),
            "--height" => height = Some(parse_dim_flag(args, &mut idx, "--height")?),
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for select resize"
                )));
            }
        }
    }
    Ok(Command::SelectResize {
        width: width.ok_or_else(|| usage_err("select resize requires --width"))?,
        height: height.ok_or_else(|| usage_err("select resize requires --height"))?,
    })
}

fn parse_transform(args: &[String]) -> Result<Command, CliUsageError> {
    let (mut op, mut target) = (None, TransformTarget::Auto);
    let mut idx = 0;
    while let Some(arg) = args.get(idx) {
        idx += 1;
        match arg.as_str() {
            "--op" => op = Some(parse_transform_op(take_value(args, &mut idx, "--op")?)?),
            "--target" => {
                target = match take_value(args, &mut idx, "--target")? {
                    "auto" => TransformTarget::Auto,
                    "selection" => TransformTarget::Selection,
                    "canvas" => TransformTarget::Canvas,
                    other => {
                        return Err(usage_err(format!(
                            "--target must be auto, selection, or canvas, got '{other}'"
                        )));
                    }
                };
            }
            other if !other.starts_with('-') && op.is_none() => {
                op = Some(parse_transform_op(other)?);
            }
            other => {
                return Err(usage_err(format!(
                    "Unknown argument '{other}' for transform"
                )));
            }
        }
    }
    Ok(Command::Transform {
        operation: op.ok_or_else(|| usage_err("transform requires an operation"))?,
        target,
    })
}

fn parse_transform_op(raw: &str) -> Result<ImageTransform, CliUsageError> {
    match raw {
        "flip_horizontal" | "flip-horizontal" => Ok(ImageTransform::FlipHorizontal),
        "flip_vertical" | "flip-vertical" => Ok(ImageTransform::FlipVertical),
        "rotate_90_cw" | "rotate-90-cw" => Ok(ImageTransform::Rotate90Cw),
        "rotate_90_ccw" | "rotate-90-ccw" => Ok(ImageTransform::Rotate90Ccw),
        "rotate_180" | "rotate-180" => Ok(ImageTransform::Rotate180),
        "invert_colors" | "invert-colors" => Ok(ImageTransform::InvertColors),
        other => Err(usage_err(format!("Unknown transform operation '{other}'"))),
    }
}

fn parse_history(args: &[String]) -> Result<Command, CliUsageError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(usage_err(
            "Usage: crust-cli history <undo|redo> [--steps N]",
        ));
    };
    let rest = args.get(1..).unwrap_or_default();
    let mut steps = 1_u32;
    let mut idx = 0;
    while let Some(flag) = rest.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--steps" => {
                steps = parse_u32_flag(take_value(rest, &mut idx, "--steps")?, "--steps", 1, 100)?;
            }
            other => {
                return Err(usage_err(format!(
                    "Unknown option '{other}' for history {sub}"
                )));
            }
        }
    }
    match sub {
        "undo" => Ok(Command::HistoryUndo { steps }),
        "redo" => Ok(Command::HistoryRedo { steps }),
        other => Err(usage_err(format!("Unknown history subcommand '{other}'"))),
    }
}

fn parse_view(args: &[String]) -> Result<Command, CliUsageError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(usage_err(
            "Usage: crust-cli view zoom <--factor F | --step in|out|reset>",
        ));
    };
    if sub != "zoom" {
        return Err(usage_err(format!("Unknown view subcommand '{sub}'")));
    }
    let rest = args.get(1..).unwrap_or_default();
    let (mut factor, mut step) = (None, None);
    let mut idx = 0;
    while let Some(flag) = rest.get(idx) {
        idx += 1;
        match flag.as_str() {
            "--factor" => {
                let raw = take_value(rest, &mut idx, "--factor")?;
                let parsed = raw
                    .parse::<f64>()
                    .map_err(|_| usage_err("--factor must be a number in 0.25..=16.0"))?;
                if !parsed.is_finite() || !(0.25..=16.0).contains(&parsed) {
                    return Err(usage_err("--factor must be in 0.25..=16.0"));
                }
                factor = Some(parsed);
            }
            "--step" => {
                step = Some(match take_value(rest, &mut idx, "--step")? {
                    "in" => ZoomStep::In,
                    "out" => ZoomStep::Out,
                    "reset" => ZoomStep::Reset,
                    other => {
                        return Err(usage_err(format!(
                            "--step must be in, out, or reset, got '{other}'"
                        )));
                    }
                });
            }
            other => return Err(usage_err(format!("Unknown option '{other}' for view zoom"))),
        }
    }
    match (factor, step) {
        (Some(f), None) => Ok(Command::ViewZoomFactor { factor: f }),
        (None, Some(s)) => Ok(Command::ViewZoomStep { step: s }),
        _ => Err(usage_err(
            "view zoom requires exactly one of --factor or --step",
        )),
    }
}
