//! Document title, zoom percentage, and status bar summary formatting helpers.

use std::borrow::Cow;

use crust_core::{BrushTip, Tool};

use super::{PaintAppState, tool_label};

/// Returns the short 3-character display code for `tip` (`"RND"`, `"SQR"`, `"1PX"`, `"DMD"`, `"DTH"`).
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const fn brush_tip_code(tip: BrushTip) -> &'static str {
    match tip {
        BrushTip::Round => "RND",
        BrushTip::Square => "SQR",
        BrushTip::Pixel1px => "1PX",
        BrushTip::Diamond => "DMD",
        BrushTip::Dither => "DTH",
    }
}

/// Returns the canonical status badge word for document cleanliness (`"modified"` or `"clean"`).
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const fn dirty_status_word(dirty: bool) -> &'static str {
    if dirty { "modified" } else { "clean" }
}

impl PaintAppState {
    /// Formats the document basename for titles and status chips (`"Untitled"` when unsaved).
    #[must_use]
    pub(crate) fn document_name(&self) -> Cow<'_, str> {
        self.active_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or(Cow::Borrowed("Untitled"), |name| name.to_string_lossy())
    }

    /// Formats the current viewport zoom as a rounded whole percentage string (e.g., `"100%"`).
    #[must_use]
    pub(crate) fn zoom_percent_label(&self) -> String {
        format!("{:.0}%", (self.zoom * 100.0).round())
    }

    /// Formats the configured minimum pixel-grid zoom as the smallest whole percentage
    /// whose stored `f32` zoom factor meets or exceeds `pixel_grid_min_zoom`.
    #[must_use]
    pub(crate) fn pixel_grid_min_zoom_percent(&self) -> String {
        let threshold = self.preferences.pixel_grid_min_zoom;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "pixel-grid zoom bounds are positive finite preferences"
        )]
        let min_pct = (crate::preferences::MIN_PIXEL_GRID_ZOOM * 100.0).floor() as u32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "pixel-grid zoom bounds are positive finite preferences"
        )]
        let max_pct = (crate::preferences::MAX_PIXEL_GRID_ZOOM * 100.0).ceil() as u32;
        #[expect(
            clippy::cast_precision_loss,
            reason = "pixel grid percentages are bounded by MAX_PIXEL_GRID_ZOOM"
        )]
        let pct = (min_pct..=max_pct)
            .find(|&p| (p as f32 / 100.0) >= threshold)
            .unwrap_or(max_pct);
        format!("{pct}%")
    }

    /// Formats the hover tooltip for `View -> Pixel Grid` when enabled below threshold.
    #[must_use]
    pub(crate) fn pixel_grid_menu_tooltip(&self) -> String {
        let min_pct = self.pixel_grid_min_zoom_percent();
        let current = self.zoom_percent_label();
        if current == min_pct {
            format!("Visible at {min_pct}+ zoom (currently below {min_pct})")
        } else {
            format!("Visible at {min_pct}+ zoom (currently {current})")
        }
    }

    /// Formats the bottom status-bar summary string.
    #[must_use]
    pub(crate) fn status_bar_summary(&self) -> String {
        let coords = self
            .cursor_pos
            .map_or_else(|| "(-, -)".to_owned(), |p| format!("({}, {})", p.x, p.y));
        let path_label = self
            .active_path
            .as_ref()
            .map_or_else(|| "Untitled".to_owned(), |p| p.display().to_string());
        let dirty = self.canvas.is_dirty();
        let word = dirty_status_word(dirty);
        let state_glyph = if dirty { "◆" } else { "✔" };
        let state_label = format!("{state_glyph} {word}");
        let tool_summary = if self.tool == Tool::Text {
            format!("{} ({} px)", tool_label(self.tool), self.font_size)
        } else if matches!(self.tool, Tool::Pencil | Tool::Eraser)
            && self.style.tip != BrushTip::Round
        {
            format!(
                "{} ({} px · {})",
                tool_label(self.tool),
                self.style.effective_stamp_size(),
                brush_tip_code(self.style.tip),
            )
        } else {
            format!(
                "{} ({} px)",
                tool_label(self.tool),
                u32::from(self.style.effective_size()),
            )
        };
        let dims = self.resize_drag.map_or_else(
            || format!("{}x{}", self.canvas.width(), self.canvas.height()),
            |drag| {
                format!(
                    "{}x{} → {}x{}",
                    self.canvas.width(),
                    self.canvas.height(),
                    drag.preview_width,
                    drag.preview_height
                )
            },
        );
        format!(
            "{coords} · {dims} · {tool_summary} · {} · {path_label} · {state_label}",
            self.zoom_percent_label(),
        )
    }

    /// Formats the window and page title including document name, dirty marker, and version.
    #[must_use]
    pub(crate) fn window_title(&self) -> String {
        let doc = self.document_name();
        crust_core::version::format_window_title(&doc, self.canvas.is_dirty())
    }
}
