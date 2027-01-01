//! Offline `--file <path.png>` execution directly against `crust-core`.

use std::fs;
use std::path::Path;

use crust_core::{
    BrushTip, Canvas, DEFAULT_PRIMARY_COLOR, DEFAULT_SECONDARY_COLOR, ImageTransform, Point,
    ShapeParams, StrokeStyle, font_size_for_scale,
};
use serde_json::{Value, json};

use crate::cli::{Command, ResizeMode, TransformTarget, format_color_hex};
use crate::live::{CliOutput, RuntimeError};

fn canvas_state_json(canvas: &Canvas, file: &Path) -> Value {
    json!({
        "width": canvas.width(),
        "height": canvas.height(),
        "dirty": canvas.is_dirty(),
        "file_path": file.display().to_string(),
        "zoom": 1.0,
        "primary_color": "#000000",
        "secondary_color": "#FFFFFF",
        "active_tool": "pencil",
        "brush_tip": BrushTip::default().as_str(),
        "undo_depth": 0,
        "redo_depth": 0,
        "can_undo": false,
        "can_redo": false,
        "selection": null,
    })
}

fn mutation_json(canvas: &Canvas, file: &Path, message: &str) -> CliOutput {
    CliOutput::Json(json!({
        "ok": true,
        "message": message,
        "state": canvas_state_json(canvas, file),
    }))
}

fn load_headless_canvas(file: &Path) -> Result<Canvas, RuntimeError> {
    Canvas::load_png(file)
        .map_err(|err| RuntimeError(format!("Failed loading {}: {err}", file.display())))
}

fn save_headless_canvas(canvas: &mut Canvas, target: &Path) -> Result<(), RuntimeError> {
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|err| RuntimeError(format!("Failed creating {}: {err}", parent.display())))?;
    }
    canvas
        .save_png(target)
        .map_err(|err| RuntimeError(format!("Failed saving {}: {err}", target.display())))?;
    canvas.mark_clean();
    Ok(())
}

/// Runs a parsed command offline against `file` using `crust-core`.
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn execute_headless(
    cmd: &Command,
    file: &Path,
    json_mode: bool,
) -> Result<CliOutput, RuntimeError> {
    match cmd {
        Command::State => {
            let canvas = load_headless_canvas(file)?;
            Ok(CliOutput::Json(canvas_state_json(&canvas, file)))
        }
        Command::CanvasNew(_)
        | Command::CanvasOpen(_)
        | Command::CanvasPlace { .. }
        | Command::CanvasSave(_)
        | Command::CanvasPng { .. }
        | Command::CanvasResize { .. }
        | Command::CanvasClear(_) => execute_headless_canvas(cmd, file, json_mode),
        Command::DrawStroke(_)
        | Command::DrawShape(_)
        | Command::DrawFill { .. }
        | Command::DrawText(_)
        | Command::DrawEyedropper { .. } => execute_headless_draw(cmd, file),
        Command::Transform { operation, target } => {
            if matches!(target, TransformTarget::Selection) {
                return Err(RuntimeError(
                    "Selection transform requires a live session".to_owned(),
                ));
            }
            let mut canvas = load_headless_canvas(file)?;
            canvas.apply_transform(*operation);
            save_headless_canvas(&mut canvas, file)?;
            Ok(mutation_json(&canvas, file, transform_summary(*operation)))
        }
        Command::Health
        | Command::SelectSet { .. }
        | Command::SelectMove { .. }
        | Command::SelectCommit
        | Command::SelectCancel
        | Command::SelectCut
        | Command::SelectCopy
        | Command::SelectPaste { .. }
        | Command::SelectResize { .. }
        | Command::SelectDelete
        | Command::SelectCrop
        | Command::HistoryUndo { .. }
        | Command::HistoryRedo { .. }
        | Command::ViewZoomFactor { .. }
        | Command::ViewZoomStep { .. } => Err(RuntimeError(
            "Command requires a live crust GUI session (omit --file)".to_owned(),
        )),
        Command::Help
        | Command::VersionFlag
        | Command::Version
        | Command::UpdateCheck
        | Command::OpenApi => Err(RuntimeError(
            "Internal dispatch error: global command reached headless runner".to_owned(),
        )),
    }
}

fn execute_headless_canvas_place(
    path: &str,
    at: Option<Point>,
    file: &Path,
) -> Result<CliOutput, RuntimeError> {
    let mut canvas = load_headless_canvas(file)?;
    let overlay = load_headless_canvas(Path::new(path))?;
    let origin = at.unwrap_or_else(|| Point::new(0, 0));
    let _ = canvas
        .place_canvas(&overlay, origin, DEFAULT_SECONDARY_COLOR)
        .map_err(|msg| RuntimeError(format!("Placed {msg}")))?;
    save_headless_canvas(&mut canvas, file)?;
    Ok(mutation_json(&canvas, file, &format!("Placed {path}")))
}

fn execute_headless_canvas(
    cmd: &Command,
    file: &Path,
    json_mode: bool,
) -> Result<CliOutput, RuntimeError> {
    match cmd {
        Command::CanvasNew(spec) => {
            let mut canvas = Canvas::new(
                spec.width,
                spec.height,
                spec.fill.unwrap_or(DEFAULT_SECONDARY_COLOR),
            )
            .map_err(|err| RuntimeError(err.to_string()))?;
            save_headless_canvas(&mut canvas, file)?;
            Ok(mutation_json(
                &canvas,
                file,
                &format!("Created {}x{} canvas", spec.width, spec.height),
            ))
        }
        Command::CanvasOpen(path) => {
            let mut canvas = load_headless_canvas(Path::new(path))?;
            if Path::new(path) != file {
                save_headless_canvas(&mut canvas, file)?;
            }
            Ok(mutation_json(&canvas, file, &format!("Opened {path}")))
        }
        Command::CanvasPlace { path, at, .. } => execute_headless_canvas_place(path, *at, file),
        Command::CanvasSave(path) => {
            let mut canvas = load_headless_canvas(file)?;
            let dest = path.as_deref().map_or(file, Path::new);
            save_headless_canvas(&mut canvas, dest)?;
            Ok(mutation_json(
                &canvas,
                dest,
                &format!("Saved {}", dest.display()),
            ))
        }
        Command::CanvasPng { out } => {
            let canvas = load_headless_canvas(file)?;
            let bytes = canvas
                .to_png_bytes()
                .map_err(|err| RuntimeError(format!("PNG encode failed: {err}")))?;
            crate::live::format_png_output(bytes, out.as_deref(), json_mode)
        }
        Command::CanvasResize {
            width,
            height,
            mode,
            fill,
        } => {
            let mut canvas = load_headless_canvas(file)?;
            match mode {
                ResizeMode::Crop => canvas
                    .resize(*width, *height, fill.unwrap_or(DEFAULT_SECONDARY_COLOR))
                    .map_err(|err| RuntimeError(err.to_string()))?,
                ResizeMode::Stretch => canvas
                    .resize_stretch(*width, *height)
                    .map_err(|err| RuntimeError(err.to_string()))?,
            }
            save_headless_canvas(&mut canvas, file)?;
            Ok(mutation_json(
                &canvas,
                file,
                &format!("Resized canvas to {width}x{height}"),
            ))
        }
        Command::CanvasClear(clear_color) => {
            let mut canvas = load_headless_canvas(file)?;
            canvas.clear(clear_color.unwrap_or(DEFAULT_SECONDARY_COLOR));
            save_headless_canvas(&mut canvas, file)?;
            Ok(mutation_json(&canvas, file, "Cleared canvas"))
        }
        _ => Err(RuntimeError(
            "Unsupported headless canvas command".to_owned(),
        )),
    }
}

fn execute_headless_draw(cmd: &Command, file: &Path) -> Result<CliOutput, RuntimeError> {
    match cmd {
        Command::DrawStroke(spec) => {
            let mut canvas = load_headless_canvas(file)?;
            let draw_color = spec.color.unwrap_or_else(|| {
                spec.tool
                    .default_color(DEFAULT_PRIMARY_COLOR, DEFAULT_SECONDARY_COLOR)
            });
            let style = StrokeStyle::new(spec.size, false).with_tip(spec.tip);
            let _ = canvas.draw_stroke(&spec.points, draw_color, style);
            save_headless_canvas(&mut canvas, file)?;
            Ok(mutation_json(&canvas, file, "Applied stroke"))
        }
        Command::DrawShape(spec) => {
            let mut canvas = load_headless_canvas(file)?;
            let params = ShapeParams::resolve(
                spec.kind,
                spec.from,
                spec.to,
                spec.thickness,
                spec.fill_mode,
                spec.color,
                spec.fill_color,
                DEFAULT_PRIMARY_COLOR,
                DEFAULT_SECONDARY_COLOR,
            );
            canvas.draw_shape(params);
            save_headless_canvas(&mut canvas, file)?;
            Ok(mutation_json(&canvas, file, "Applied shape"))
        }
        Command::DrawFill { x, y, color } => {
            let mut canvas = load_headless_canvas(file)?;
            if !canvas.in_bounds(*x, *y) {
                return Err(RuntimeError(format!(
                    "Fill point ({x}, {y}) is outside canvas bounds"
                )));
            }
            let _ = canvas.flood_fill(Point::new(*x, *y), color.unwrap_or(DEFAULT_PRIMARY_COLOR));
            save_headless_canvas(&mut canvas, file)?;
            Ok(mutation_json(&canvas, file, "Applied flood fill"))
        }
        Command::DrawText(spec) => {
            let mut canvas = load_headless_canvas(file)?;
            let style = crust_core::TextStyle {
                color: spec.color.unwrap_or(DEFAULT_PRIMARY_COLOR),
                font_size: font_size_for_scale(spec.scale),
                align: spec.align,
                outline_width: spec.outline_width,
                outline_color: spec.outline_color.unwrap_or(DEFAULT_PRIMARY_COLOR),
            };
            let _ = canvas.draw_text_styled(Point::new(spec.x, spec.y), &spec.text, style);
            save_headless_canvas(&mut canvas, file)?;
            Ok(mutation_json(&canvas, file, "Placed text"))
        }
        Command::DrawEyedropper { x, y, slot } => {
            let canvas = load_headless_canvas(file)?;
            let picked = canvas.pick_color(Point::new(*x, *y)).ok_or_else(|| {
                RuntimeError(format!(
                    "Eyedropper point ({x}, {y}) is outside canvas bounds"
                ))
            })?;
            Ok(CliOutput::Json(json!({
                "ok": true,
                "color": format_color_hex(picked),
                "slot": slot.as_str(),
                "state": canvas_state_json(&canvas, file),
            })))
        }
        _ => Err(RuntimeError("Unsupported headless draw command".to_owned())),
    }
}

const fn transform_summary(op: ImageTransform) -> &'static str {
    match op {
        ImageTransform::FlipHorizontal => "Flipped horizontally",
        ImageTransform::FlipVertical => "Flipped vertically",
        ImageTransform::Rotate90Cw => "Rotated 90 CW",
        ImageTransform::Rotate90Ccw => "Rotated 90 CCW",
        ImageTransform::Rotate180 => "Rotated 180",
        ImageTransform::InvertColors => "Inverted colors",
    }
}
