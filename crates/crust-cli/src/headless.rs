//! Offline `--file <path.png>` execution directly against `crust-core`.

use std::fs;
use std::path::Path;

use crust_core::{Canvas, Color, ImageTransform, Point, StrokeStyle};
use serde_json::{Value, json};

use crate::cli::{
    Command, FillMode, ResizeMode, ShapeKind, ShapeSpec, StrokeTool, TransformTarget,
    format_color_hex,
};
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

fn apply_shape(canvas: &mut Canvas, args: &ShapeSpec) {
    let outline = args.color.unwrap_or(Color::BLACK);
    let fill = args.fill_color.unwrap_or(match args.fill_mode {
        FillMode::Both => Color::WHITE,
        FillMode::Outline | FillMode::Filled => outline,
    });
    match args.kind {
        ShapeKind::Line => {
            canvas.draw_line(
                args.from,
                args.to,
                outline,
                StrokeStyle::new(args.thickness, false),
            );
        }
        ShapeKind::Rect => match args.fill_mode {
            FillMode::Outline => {
                canvas.draw_rect(
                    args.from,
                    args.to,
                    outline,
                    StrokeStyle::new(args.thickness, false),
                );
            }
            FillMode::Filled => {
                canvas.draw_rect(
                    args.from,
                    args.to,
                    fill,
                    StrokeStyle::new(args.thickness, true),
                );
            }
            FillMode::Both => {
                canvas.draw_rect(
                    args.from,
                    args.to,
                    fill,
                    StrokeStyle::new(args.thickness, true),
                );
                canvas.draw_rect(
                    args.from,
                    args.to,
                    outline,
                    StrokeStyle::new(args.thickness, false),
                );
            }
        },
        ShapeKind::Ellipse => match args.fill_mode {
            FillMode::Outline => {
                canvas.draw_ellipse(
                    args.from,
                    args.to,
                    outline,
                    StrokeStyle::new(args.thickness, false),
                );
            }
            FillMode::Filled => {
                canvas.draw_ellipse(
                    args.from,
                    args.to,
                    fill,
                    StrokeStyle::new(args.thickness, true),
                );
            }
            FillMode::Both => {
                canvas.draw_ellipse(
                    args.from,
                    args.to,
                    fill,
                    StrokeStyle::new(args.thickness, true),
                );
                canvas.draw_ellipse(
                    args.from,
                    args.to,
                    outline,
                    StrokeStyle::new(args.thickness, false),
                );
            }
        },
    }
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
    let full = crust_core::SelectionRect::new(0, 0, overlay.width(), overlay.height())
        .ok_or_else(|| RuntimeError("Placed image has zero dimensions".to_owned()))?;
    let region = overlay
        .copy_region(full)
        .ok_or_else(|| RuntimeError("Placed image exceeds buffer limits".to_owned()))?;
    let origin = at.unwrap_or_else(|| Point::new(0, 0));
    let projected_w = canvas.width().max(region.width());
    let projected_h = canvas.height().max(region.height());
    let pw = i32::try_from(region.width())
        .map_err(|_| RuntimeError("Placed image width overflows coordinates".to_owned()))?;
    let ph = i32::try_from(region.height())
        .map_err(|_| RuntimeError("Placed image height overflows coordinates".to_owned()))?;
    let _bounds = crust_core::SelectionRect::from_points_clamped(
        origin,
        Point::new(
            origin.x.saturating_add(pw.saturating_sub(1)),
            origin.y.saturating_add(ph.saturating_sub(1)),
        ),
        projected_w,
        projected_h,
    )
    .ok_or_else(|| RuntimeError("Placed image does not intersect the canvas".to_owned()))?;
    if projected_w > canvas.width() || projected_h > canvas.height() {
        canvas
            .resize(projected_w, projected_h, Color::WHITE)
            .map_err(|err| RuntimeError(err.to_string()))?;
    }
    let _ = canvas.composite_region(origin, &region);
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
            let mut canvas =
                Canvas::new(spec.width, spec.height, spec.fill.unwrap_or(Color::WHITE))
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
                    .resize(*width, *height, fill.unwrap_or(Color::WHITE))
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
            canvas.clear(clear_color.unwrap_or(Color::WHITE));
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
            let draw_color = spec.color.unwrap_or(match spec.tool {
                StrokeTool::Pencil => Color::BLACK,
                StrokeTool::Eraser => Color::WHITE,
            });
            let style = StrokeStyle::new(spec.size, false);
            if let Some(&first) = spec.points.first() {
                canvas.draw_brush_stamp(first, draw_color, style.effective_size());
                let mut prev = first;
                for &next in spec.points.iter().skip(1) {
                    canvas.draw_line(prev, next, draw_color, style);
                    prev = next;
                }
            }
            save_headless_canvas(&mut canvas, file)?;
            Ok(mutation_json(&canvas, file, "Applied stroke"))
        }
        Command::DrawShape(spec) => {
            let mut canvas = load_headless_canvas(file)?;
            apply_shape(&mut canvas, spec);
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
            let _ = canvas.flood_fill(Point::new(*x, *y), color.unwrap_or(Color::BLACK));
            save_headless_canvas(&mut canvas, file)?;
            Ok(mutation_json(&canvas, file, "Applied flood fill"))
        }
        Command::DrawText(spec) => {
            let mut canvas = load_headless_canvas(file)?;
            let _ = canvas.draw_text(
                Point::new(spec.x, spec.y),
                &spec.text,
                spec.color.unwrap_or(Color::BLACK),
                spec.scale.saturating_mul(8),
            );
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
