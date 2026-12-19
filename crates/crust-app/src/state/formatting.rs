//! Document title, zoom percentage, and status bar summary formatting helpers.

use std::borrow::Cow;

use crust_core::Tool;

use super::{PaintAppState, tool_label};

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
        let state_label = if self.canvas.is_dirty() {
            "◆ modified"
        } else {
            "✔ clean"
        };
        let size_px = if self.tool == Tool::Text {
            self.font_size
        } else {
            u32::from(self.style.effective_size())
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
            "{coords} · {dims} · {} ({size_px} px) · {} · {path_label} · {state_label}",
            tool_label(self.tool),
            self.zoom_percent_label(),
        )
    }

    /// Formats the native window title including document name and dirty marker.
    #[must_use]
    pub(crate) fn window_title(&self) -> String {
        let doc = self.document_name();
        let dirty = if self.canvas.is_dirty() { "*" } else { "" };
        format!("{doc}{dirty} - Crust")
    }
}
