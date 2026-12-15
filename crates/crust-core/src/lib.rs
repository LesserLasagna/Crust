//! Core headless pixel-painting engine for Crust.

pub mod canvas;
pub mod color;
pub mod constrain;
pub mod history;
pub mod io;
pub mod selection;
pub mod tools;
pub mod transforms;

pub use canvas::{Canvas, CanvasError, Point};
pub use color::{Color, PALETTE_16};
pub use constrain::constrain_shape_end;
pub use history::{DEFAULT_MAX_SNAPSHOTS, History};
pub use io::{IoError, MAX_PNG_DIMENSION};
pub use selection::{SelectionBuffer, SelectionRect};
pub use tools::{StrokeStyle, Tool};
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
