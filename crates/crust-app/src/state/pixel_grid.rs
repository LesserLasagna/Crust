//! Pixel grid overlay toggle and its zoom visibility threshold on [`PaintAppState`].

use super::PaintAppState;

/// Default minimum viewport zoom (`400%`) at which the pixel grid is drawn.
#[cfg(test)]
pub(super) const PIXEL_GRID_MIN_ZOOM: f32 = crate::preferences::DEFAULT_PIXEL_GRID_ZOOM;

impl PaintAppState {
    /// Returns the configured minimum pixel-grid zoom as a rounded whole percentage.
    #[must_use]
    pub(crate) fn pixel_grid_min_zoom_percent(&self) -> String {
        format!(
            "{:.0}%",
            (self.preferences.pixel_grid_min_zoom * 100.0).round()
        )
    }

    /// Flips the pixel grid overlay and reports the new state in the status bar.
    /// When enabled below the configured minimum zoom threshold, names the zoom
    /// needed before lines appear. The canvas, history, and any open preview are
    /// left untouched.
    pub(crate) fn toggle_pixel_grid(&mut self) {
        self.show_pixel_grid = !self.show_pixel_grid;
        if self.show_pixel_grid {
            if self.pixel_grid_visible() {
                "Pixel grid on".clone_into(&mut self.status_message);
            } else {
                self.status_message = format!(
                    "Pixel grid on (zoom to {}+ to show)",
                    self.pixel_grid_min_zoom_percent()
                );
            }
        } else {
            "Pixel grid off".clone_into(&mut self.status_message);
        }
    }

    /// Returns `true` when the pixel grid is enabled and zoom meets or exceeds
    /// the configured pixel-grid minimum zoom threshold (default `4.0` / `400%`).
    #[must_use]
    pub(crate) const fn pixel_grid_visible(&self) -> bool {
        self.show_pixel_grid && self.zoom >= self.preferences.pixel_grid_min_zoom
    }
}
