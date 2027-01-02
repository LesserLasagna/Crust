//! Core headless pixel-painting engine for Crust.

pub mod canvas;
pub mod catalog;
pub mod color;
pub mod constrain;
pub mod history;
pub mod io;
pub mod ops;
pub mod selection;
pub mod text;
pub mod tools;
pub mod transforms;
pub mod version;

pub use canvas::{Canvas, CanvasError, Point, ResizeMode};
pub use color::{Color, DEFAULT_PRIMARY_COLOR, DEFAULT_SECONDARY_COLOR, PALETTE_16};
pub use constrain::constrain_shape_end;
pub use history::{DEFAULT_EDIT_LABEL, DEFAULT_MAX_SNAPSHOTS, History};
pub use io::{
    IoError, MAX_CANVAS_RGBA_BYTES, MAX_PNG_DIMENSION, MAX_PNG_FILE_BYTES, read_limited_bytes,
};
pub use ops::{
    CanvasPlaceSpec, CanvasResizeSpec, CanvasSpec, ColorSlot, DrawFillSpec, EyedropperSpec,
    FillMode, MAX_BRUSH_SIZE, MAX_HISTORY_STEPS, MAX_STROKE_POINTS, MAX_ZOOM, MIN_BRUSH_SIZE,
    MIN_HISTORY_STEPS, MIN_ZOOM, OperationGroup, PaintOperation, ShapeKind, ShapeParams, ShapeSpec,
    StrokeSpec, StrokeTool, TextSpec, TransformTarget, ZoomAction, ZoomStep,
};
pub use selection::{
    PlacementGeometry, SelectionBuffer, SelectionRect, compute_placement_geometry,
};
pub use text::{
    DEFAULT_FONT_SIZE, DEFAULT_TEXT_SCALE, GLYPH_HEIGHT, GLYPH_WIDTH, MAX_FONT_SIZE,
    MAX_OUTLINE_WIDTH, MAX_TEXT_CHARS, MAX_TEXT_SCALE, MIN_FONT_SIZE, MIN_TEXT_SCALE, TextAlign,
    TextStyle, font_scale, font_size_for_scale, normalize_font_size, text_extent,
    text_extent_styled,
};
pub use tools::{BrushTip, StrokeStyle, Tool, brush_stamp_bounds, for_each_brush_stamp_pixel};
pub use transforms::ImageTransform;

/// Returns the crate name for smoke verification during bootstrap.
#[must_use]
pub const fn crate_name() -> &'static str {
    "crust-core"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn smoke_crate_name() {
        assert_eq!(crate_name(), "crust-core");
    }
}
