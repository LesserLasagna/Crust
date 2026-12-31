//! End-to-end PNG workflows through the public `crust-core` API: draw with
//! the tools, save to a real file, load it back, keep editing.

use std::error::Error;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use crust_core::{
    Canvas, CanvasError, Color, History, IoError, MAX_CANVAS_RGBA_BYTES, MAX_PNG_DIMENSION,
    MAX_PNG_FILE_BYTES, Point, StrokeStyle,
};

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

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn patch_ihdr_dimensions(png_bytes: &mut [u8], width: u32, height: u32) -> bool {
    let Some(w) = png_bytes.get_mut(16..20) else {
        return false;
    };
    w.copy_from_slice(&width.to_be_bytes());
    let Some(h) = png_bytes.get_mut(20..24) else {
        return false;
    };
    h.copy_from_slice(&height.to_be_bytes());
    let Some(payload) = png_bytes.get(12..29) else {
        return false;
    };
    let crc = crc32(payload);
    let Some(crc_slot) = png_bytes.get_mut(29..33) else {
        return false;
    };
    crc_slot.copy_from_slice(&crc.to_be_bytes());
    true
}

#[test]
fn oversized_png_file_and_rgba_budget_are_rejected_cleanly() {
    let oversized = TempPng::new("oversized-file");
    let file = File::create(&oversized.0).expect("create sparse file");
    file.set_len(MAX_PNG_FILE_BYTES + 1).expect("set len");
    drop(file);

    let file_err = Canvas::load_png(&oversized.0).expect_err("oversized file must fail");
    assert!(matches!(
        file_err,
        IoError::Io(ref err) if err.kind() == ErrorKind::InvalidData
    ));
    assert!(file_err.source().is_some());
    assert!(
        file_err
            .to_string()
            .contains(&format!("{MAX_PNG_FILE_BYTES} bytes")),
        "unexpected error: {file_err}"
    );

    assert_eq!(MAX_CANVAS_RGBA_BYTES, 64 * 1024 * 1024);
    let over_rgba = TempPng::new("oversized-rgba");
    let mut crafted = Canvas::new(2, 2, Color::RED)
        .expect("canvas")
        .to_png_bytes()
        .expect("encode");
    assert!(patch_ihdr_dimensions(&mut crafted, 4097, 4096));
    fs::write(&over_rgba.0, &crafted).expect("write crafted png");

    let dim_err = Canvas::load_png(&over_rgba.0).expect_err("RGBA over budget must fail");
    assert!(matches!(
        dim_err,
        IoError::InvalidDimensions(CanvasError::DimensionsOverflow {
            width: 4097,
            height: 4096
        })
    ));
    assert!(dim_err.source().is_some());
    assert!(
        dim_err.to_string().contains("4097x4096"),
        "unexpected error: {dim_err}"
    );

    let bytes_err = Canvas::from_png_bytes(&crafted).expect_err("from_png_bytes must enforce cap");
    assert!(matches!(
        bytes_err,
        IoError::InvalidDimensions(CanvasError::DimensionsOverflow {
            width: 4097,
            height: 4096
        })
    ));
}

#[test]
fn creation_resize_save_and_reopen_share_the_rgba_budget() {
    assert!(matches!(
        Canvas::new(4097, 4096, Color::BLACK),
        Err(CanvasError::DimensionsOverflow {
            width: 4097,
            height: 4096
        })
    ));
    assert!(matches!(
        Canvas::from_rgba(4097, 4096, Vec::new()),
        Err(CanvasError::DimensionsOverflow {
            width: 4097,
            height: 4096
        })
    ));

    let file = TempPng::new("budget-save-reopen");
    let mut canvas = Canvas::new(4, 3, Color::rgb(12, 34, 56)).expect("canvas");
    canvas.save_png(&file.0).expect("initial save");
    let original_png = fs::read(&file.0).expect("read original png");

    // Oversized crop/stretch resizes fail without mutating canvas or saved file.
    assert!(matches!(
        canvas.resize(4097, 4096, Color::WHITE),
        Err(CanvasError::DimensionsOverflow {
            width: 4097,
            height: 4096
        })
    ));
    assert!(matches!(
        canvas.resize_stretch(4097, 4096),
        Err(CanvasError::DimensionsOverflow {
            width: 4097,
            height: 4096
        })
    ));
    assert_eq!((canvas.width(), canvas.height()), (4, 3));
    assert!(!canvas.is_dirty());
    assert_eq!(fs::read(&file.0).expect("read untouched"), original_png);

    // Valid resize -> save -> reopen succeeds identically.
    canvas.resize(8, 6, Color::WHITE).expect("valid resize");
    canvas.save_png(&file.0).expect("save resized");
    let reopened = Canvas::load_png(&file.0).expect("reopen resized");
    assert_eq!((reopened.width(), reopened.height()), (8, 6));
    assert_eq!(reopened.as_rgba(), canvas.as_rgba());
    assert!(!reopened.is_dirty());
}

#[test]
fn constructed_edge_canvases_round_trip_through_png_encode_and_decode() {
    for (width, height) in [
        (MAX_PNG_DIMENSION, 1),
        (1, MAX_PNG_DIMENSION),
        (MAX_PNG_DIMENSION, 1024),
    ] {
        let mut canvas = Canvas::new(width, height, Color::WHITE).expect("edge canvas constructs");
        let max_x = i32::try_from(width - 1).expect("max_x fits i32");
        let max_y = i32::try_from(height - 1).expect("max_y fits i32");
        assert!(canvas.set_pixel(0, 0, Color::RED));
        assert!(canvas.set_pixel(max_x, max_y, Color::BLUE));

        let encoded = canvas.to_png_bytes().expect("edge canvas encodes");
        let decoded = Canvas::from_png_bytes(&encoded).expect("edge canvas decodes");
        assert_eq!((decoded.width(), decoded.height()), (width, height));
        assert_eq!(decoded.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(decoded.get_pixel(max_x, max_y), Some(Color::BLUE));
    }
}
