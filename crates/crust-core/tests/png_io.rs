//! End-to-end PNG workflows through the public `crust-core` API: draw with
//! the tools, save to a real file, load it back, keep editing.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use crust_core::{Canvas, CanvasError, Color, History, IoError, Point, StrokeStyle};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A unique file path under the system temp directory, removed on drop.
struct TempPng(PathBuf);

impl TempPng {
    fn new(label: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!(
            "crust-core-it-{label}-{}-{n}.png",
            std::process::id()
        )))
    }
}

impl Drop for TempPng {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn painted_canvas() -> Result<Canvas, CanvasError> {
    let mut canvas = Canvas::new(32, 24, Color::WHITE)?;
    let thick = StrokeStyle::new(3, false);
    canvas.draw_line(Point::new(0, 0), Point::new(31, 23), Color::BLACK, thick);
    canvas.draw_rect(
        Point::new(4, 4),
        Point::new(12, 10),
        Color::rgb(200, 30, 30),
        StrokeStyle::new(1, true),
    );
    canvas.draw_ellipse(
        Point::new(16, 2),
        Point::new(30, 20),
        Color::rgba(20, 120, 220, 128),
        StrokeStyle::new(2, false),
    );
    canvas.set_pixel(31, 0, Color::rgba(0, 0, 0, 0));
    Ok(canvas)
}

#[test]
fn drawing_survives_a_save_and_load_through_a_file() {
    let file = TempPng::new("roundtrip");
    let canvas = painted_canvas().expect("canvas");
    canvas.save_png(&file.0).expect("save");

    let loaded = Canvas::load_png(&file.0).expect("load");
    assert_eq!((loaded.width(), loaded.height()), (32, 24));
    assert_eq!(loaded.as_rgba(), canvas.as_rgba());
    assert!(
        !loaded.is_dirty(),
        "a freshly loaded canvas has no unsaved edits"
    );
    assert_eq!(loaded.get_pixel(8, 7), Some(Color::rgb(200, 30, 30)));
    assert_eq!(loaded.get_pixel(31, 0), Some(Color::rgba(0, 0, 0, 0)));
}

#[test]
fn a_loaded_image_can_be_edited_undone_and_saved_again() {
    let first = TempPng::new("edit-1");
    let second = TempPng::new("edit-2");
    painted_canvas()
        .expect("canvas")
        .save_png(&first.0)
        .expect("save first");

    let mut canvas = Canvas::load_png(&first.0).expect("load");
    let original = canvas.as_rgba().to_vec();
    let mut history = History::default();

    history.push(&canvas);
    assert!(canvas.flood_fill(Point::new(1, 20), Color::rgb(0, 160, 0)));
    assert!(canvas.is_dirty());
    assert_eq!(canvas.get_pixel(1, 20), Some(Color::rgb(0, 160, 0)));

    history.push(&canvas);
    canvas.resize(40, 30, Color::WHITE).expect("resize");
    assert_eq!(canvas.get_pixel(39, 29), Some(Color::WHITE));

    assert!(history.undo(&mut canvas), "undo the resize");
    assert_eq!((canvas.width(), canvas.height()), (32, 24));
    assert!(history.undo(&mut canvas), "undo the fill");
    assert_eq!(canvas.as_rgba(), original.as_slice());
    assert!(history.redo(&mut canvas), "redo the fill");

    canvas.save_png(&second.0).expect("save second");
    let reloaded = Canvas::load_png(&second.0).expect("reload");
    assert_eq!(reloaded.get_pixel(1, 20), Some(Color::rgb(0, 160, 0)));
    assert_eq!(reloaded.as_rgba(), canvas.as_rgba());
}

#[test]
fn eyedropper_reads_back_what_the_file_stored() {
    let file = TempPng::new("eyedropper");
    let mut canvas = Canvas::new(8, 8, Color::WHITE).expect("canvas");
    canvas.draw_brush_stamp(Point::new(4, 4), Color::rgb(10, 20, 30), 3);
    canvas.save_png(&file.0).expect("save");
    let loaded = Canvas::load_png(&file.0).expect("load");
    assert_eq!(
        loaded.pick_color(Point::new(4, 4)),
        Some(Color::rgb(10, 20, 30))
    );
    assert_eq!(loaded.pick_color(Point::new(0, 0)), Some(Color::WHITE));
    assert_eq!(loaded.pick_color(Point::new(-1, 0)), None);
}

#[test]
fn file_errors_are_reported_not_panicked() {
    let missing = std::env::temp_dir().join("crust-core-it-does-not-exist.png");
    assert!(matches!(Canvas::load_png(&missing), Err(IoError::Io(_))));

    let not_a_png = TempPng::new("garbage");
    fs::write(&not_a_png.0, b"definitely not a png").expect("write");
    assert!(matches!(
        Canvas::load_png(&not_a_png.0),
        Err(IoError::Decode(_))
    ));

    let bad_dir = std::env::temp_dir()
        .join("crust-core-it-no-such-dir")
        .join("out.png");
    let canvas = Canvas::new(2, 2, Color::BLACK).expect("canvas");
    assert!(matches!(canvas.save_png(&bad_dir), Err(IoError::Io(_))));
}
