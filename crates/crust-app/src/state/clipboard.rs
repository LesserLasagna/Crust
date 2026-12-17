//! Clipboard orchestration for [`PaintAppState`] across the OS and in-app buffers.

use crust_core::{Point, SelectionBuffer, SelectionRect, Tool};

use super::{ActiveSelection, FloatingSelection, PaintAppState};
use crate::clipboard::ImageClipboard;

impl PaintAppState {
    /// Installs the system clipboard backend (called for desktop runs and clipboard tests).
    pub(crate) fn set_clipboard_backend(&mut self, backend: Box<dyn ImageClipboard>) {
        self.system_clipboard = backend;
    }

    /// Copies the active selection (or the entire canvas when no selection is active)
    /// into both the in-app and OS image clipboards.
    pub(crate) fn copy_selection(&mut self) {
        let (copied, status) = if let Some(active) = &self.selection {
            let patch = if let Some(floating) = &active.floating {
                floating.patch.clone()
            } else {
                let Some(region) = self.canvas.copy_region(active.bounds) else {
                    return;
                };
                region
            };
            (patch, "Copied selection")
        } else {
            let Ok(full_canvas) = SelectionBuffer::from_rgba(
                self.canvas.width(),
                self.canvas.height(),
                self.canvas.as_rgba().to_vec(),
            ) else {
                return;
            };
            (full_canvas, "Copied canvas")
        };

        self.clipboard = Some(copied.clone());
        match self.system_clipboard.set_image(&copied) {
            Ok(()) => status.clone_into(&mut self.status_message),
            Err(err) => {
                tracing::warn!(%err, "failed to write image to system clipboard");
                self.status_message = format!("{status} (in-app only)");
            }
        }
    }

    /// Copies the active selection into both clipboards and deletes it from the canvas.
    pub(crate) fn cut_selection(&mut self) {
        if self.selection.is_none() {
            return;
        }
        self.copy_selection();
        self.delete_selection();
        "Cut selection".clone_into(&mut self.status_message);
    }

    /// Pastes an image from the OS clipboard (falling back to the in-app clipboard)
    /// as a floating selection at `(0, 0)`, auto-expanding the canvas when needed.
    pub(crate) fn paste_selection(&mut self) {
        let Some(patch) = self.resolve_paste_patch() else {
            return;
        };

        self.confirm_text_entry();
        self.cancel_stroke();
        self.commit_floating_selection();

        let needs_expand =
            patch.width() > self.canvas.width() || patch.height() > self.canvas.height();
        let origin_snapshot = if needs_expand {
            let before = self.canvas.clone();
            let new_w = self.canvas.width().max(patch.width());
            let new_h = self.canvas.height().max(patch.height());
            if let Err(err) = self.canvas.resize(new_w, new_h, self.secondary_color) {
                self.status_message = format!("Paste failed: {err}");
                return;
            }
            Some(before)
        } else {
            None
        };

        let Ok(pw) = i32::try_from(patch.width()) else {
            return;
        };
        let Ok(ph) = i32::try_from(patch.height()) else {
            return;
        };
        let Some(bounds) = SelectionRect::from_points_clamped(
            Point::new(0, 0),
            Point::new(pw - 1, ph - 1),
            self.canvas.width(),
            self.canvas.height(),
        ) else {
            return;
        };

        self.tool = Tool::Select;
        self.selection = Some(ActiveSelection {
            bounds,
            floating: Some(FloatingSelection {
                origin_snapshot,
                patch,
                offset: Point::new(0, 0),
            }),
        });
        self.texture_dirty = true;
        "Pasted selection".clone_into(&mut self.status_message);
    }

    fn resolve_paste_patch(&mut self) -> Option<SelectionBuffer> {
        match self.system_clipboard.get_image() {
            Ok(Some(img)) => {
                self.clipboard = Some(img.clone());
                Some(img)
            }
            Ok(None) => {
                if let Some(local) = self.clipboard.clone() {
                    Some(local)
                } else {
                    "Clipboard has no image".clone_into(&mut self.status_message);
                    None
                }
            }
            Err(err) => {
                tracing::warn!(%err, "failed to read image from system clipboard");
                if let Some(local) = self.clipboard.clone() {
                    Some(local)
                } else {
                    "Clipboard unavailable".clone_into(&mut self.status_message);
                    None
                }
            }
        }
    }
}
