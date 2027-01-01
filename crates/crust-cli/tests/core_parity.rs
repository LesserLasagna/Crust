//! Integration parity test verifying `crust-cli --file` matches `crust-core` byte-for-byte.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crust_core::{
    BrushTip, Canvas, Color, DEFAULT_PRIMARY_COLOR, DEFAULT_SECONDARY_COLOR, FillMode, Point,
    ShapeKind, ShapeParams, StrokeStyle, StrokeTool, TextAlign, TextStyle, font_size_for_scale,
};

fn temp_dir(label: &str) -> Result<PathBuf, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "crust-cli-parity-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    Ok(dir)
}

fn run_cli_bounded(args: &[&str]) -> Result<(), String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_crust-cli"))
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| err.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if child.try_wait().map_err(|err| err.to_string())?.is_some() {
            let output = child.wait_with_output().map_err(|err| err.to_string())?;
            if !output.status.success() {
                return Err(format!(
                    "args={args:?} status={} stderr={}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
            return Ok(());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("crust-cli timed out for args={args:?}"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn build_parity_reference(overlay: &Canvas, expand_overlay: &Canvas) -> Result<Canvas, String> {
    let (primary, secondary) = (DEFAULT_PRIMARY_COLOR, DEFAULT_SECONDARY_COLOR);
    let mut canvas = Canvas::new(32, 24, secondary).map_err(|err| err.to_string())?;
    let diamond = StrokeStyle::new(3, false).with_tip(BrushTip::Diamond);
    canvas.draw_stroke(
        &[Point::new(2, 2), Point::new(10, 4), Point::new(10, 12)],
        StrokeTool::Pencil.default_color(primary, secondary),
        diamond,
    );
    let round = StrokeStyle::new(2, false);
    canvas.draw_stroke(
        &[Point::new(8, 4), Point::new(12, 4)],
        StrokeTool::Eraser.default_color(primary, secondary),
        round,
    );
    for (kind, start, end, thickness, fill_mode, fg, bg) in [
        (
            ShapeKind::Line,
            (1, 18),
            (20, 22),
            2,
            FillMode::Outline,
            None,
            None,
        ),
        (
            ShapeKind::Rect,
            (14, 2),
            (28, 12),
            2,
            FillMode::Outline,
            Some(Color::RED),
            None,
        ),
        (
            ShapeKind::Rect,
            (2, 8),
            (9, 16),
            1,
            FillMode::Filled,
            Some(Color::GREEN),
            None,
        ),
        (
            ShapeKind::Rect,
            (16, 4),
            (26, 10),
            1,
            FillMode::Both,
            None,
            None,
        ),
        (
            ShapeKind::Ellipse,
            (4, 10),
            (22, 22),
            2,
            FillMode::Both,
            Some(Color::BLUE),
            Some(Color::YELLOW),
        ),
    ] {
        let from = Point::new(start.0, start.1);
        let to = Point::new(end.0, end.1);
        canvas.draw_shape(ShapeParams::resolve(
            kind, from, to, thickness, fill_mode, fg, bg, primary, secondary,
        ));
    }
    let style = TextStyle {
        color: primary,
        font_size: font_size_for_scale(2),
        align: TextAlign::Center,
        outline_width: 1,
        outline_color: primary,
    };
    let _ = canvas.draw_text_styled(Point::new(16, 12), "HI\nOK", style);
    canvas.place_canvas(overlay, Point::new(24, 16), secondary)?;
    canvas.place_canvas(expand_overlay, Point::new(2, 2), secondary)?;
    Ok(canvas)
}

fn parity_commands<'a>(overlay_arg: &'a str, expand_arg: &'a str) -> Vec<Vec<&'a str>> {
    let mut cmds: Vec<Vec<&str>> = [
        "canvas new --width 32 --height 24",
        "draw stroke --tool pencil --size 3 --tip diamond --points 2,2;10,4;10,12",
        "draw stroke --tool eraser --size 2 --points 8,4;12,4",
        "draw shape --kind line --from 1,18 --to 20,22 --thickness 2",
        "draw shape --kind rect --from 14,2 --to 28,12 --color #FF0000 --fill-mode outline --thickness 2",
        "draw shape --kind rect --from 2,8 --to 9,16 --color #00FF00 --fill-mode filled",
        "draw shape --kind rect --from 16,4 --to 26,10 --fill-mode both",
        "draw shape --kind ellipse --from 4,10 --to 22,22 --color #0000FF --fill-color #FFFF00 --fill-mode both --thickness 2",
    ]
    .into_iter()
    .map(|line| line.split_whitespace().collect())
    .collect();
    cmds.push(vec![
        "draw",
        "text",
        "--x",
        "16",
        "--y",
        "12",
        "--text",
        "HI\nOK",
        "--scale",
        "2",
        "--align",
        "center",
        "--outline-width",
        "1",
    ]);
    cmds.push(vec![
        "canvas",
        "place",
        "--path",
        overlay_arg,
        "--at",
        "24,16",
        "--commit",
    ]);
    cmds.push(vec![
        "canvas", "place", "--path", expand_arg, "--at", "2,2", "--commit",
    ]);
    cmds
}

#[test]
fn headless_matches_core_whole_operations_byte_for_byte() {
    let dir = temp_dir("core").unwrap();
    let target = dir.join("work.png");
    let overlay_path = dir.join("overlay.png");
    let expand_path = dir.join("expand.png");

    let overlay = Canvas::new(12, 10, Color::rgba(255, 0, 128, 128)).unwrap();
    overlay.save_png(&overlay_path).unwrap();
    let expand_overlay = Canvas::new(36, 28, Color::rgba(0, 128, 255, 64)).unwrap();
    expand_overlay.save_png(&expand_path).unwrap();
    let reference = build_parity_reference(&overlay, &expand_overlay).unwrap();

    let file_arg = target.to_string_lossy().into_owned();
    let overlay_arg = overlay_path.to_string_lossy().into_owned();
    let expand_arg = expand_path.to_string_lossy().into_owned();
    for cmd in parity_commands(&overlay_arg, &expand_arg) {
        let mut argv = vec!["--file", &file_arg, "--json"];
        argv.extend(cmd);
        run_cli_bounded(&argv).unwrap();
    }

    assert_eq!(
        fs::read(&target).unwrap(),
        reference.to_png_bytes().unwrap()
    );
    let _ = fs::remove_dir_all(&dir);
}
