//! Pixel grid overlay toggle and its zoom visibility threshold on [`PaintAppState`].

use super::PaintAppState;

/// Minimum viewport zoom (`400%`) at which the pixel grid is drawn.
pub(super) const PIXEL_GRID_MIN_ZOOM: f32 = 4.0;

impl PaintAppState {
    /// Flips the pixel grid overlay and reports the new state in the status bar.
    /// The canvas, history, and any open preview are left untouched.
    pub(crate) fn toggle_pixel_grid(&mut self) {
        self.show_pixel_grid = !self.show_pixel_grid;
        let label = if self.show_pixel_grid {
            "Pixel grid on"
        } else {
            "Pixel grid off"
        };
        label.clone_into(&mut self.status_message);
    }

    /// Returns `true` when the pixel grid is enabled and zoom is at least
    /// [`PIXEL_GRID_MIN_ZOOM`].
    #[must_use]
    pub(crate) const fn pixel_grid_visible(&self) -> bool {
        self.show_pixel_grid && self.zoom >= PIXEL_GRID_MIN_ZOOM
    }
}
