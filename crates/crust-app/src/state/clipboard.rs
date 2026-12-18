//! Clipboard orchestration for [`PaintAppState`] across the OS and in-app buffers.

use crust_core::{Point, SelectionBuffer, SelectionRect, Tool};

use super::{ActiveSelection, ClipboardSync, FloatingSelection, PaintAppState};
use crate::clipboard::{ImageClipboard, validate_canvas_budget};

impl PaintAppState {
    /// Installs the system clipboard backend (called for desktop runs and clipboard tests).
    pub(crate) fn set_clipboard_backend(&mut self, backend: Box<dyn ImageClipboard>) {
        self.system_clipboard = backend;
    }

    /// Updates the active renderer's maximum single-texture side length in pixels.
    pub(crate) const fn set_max_texture_side(&mut self, limit: Option<u32>) {
        self.max_texture_side = limit;
    }

    /// Reads plain text from the OS clipboard when available (used by focused text widgets).
    pub(crate) fn read_clipboard_text(&mut self) -> Option<String> {
        self.system_clipboard.get_text().unwrap_or_else(|_| {
            tracing::warn!("clipboard text read failed");
            None
        })
    }

    /// Copies the active selection (or the entire canvas when no selection is active)
    /// into both the in-app and OS image clipboards.
    pub(crate) fn copy_selection(&mut self) {
        let _ = self.copy_to_clipboards();
    }

    /// Copies the active selection into both clipboards and deletes it from the canvas.
    pub(crate) fn cut_selection(&mut self) {
        if self.selection.is_none() {
            return;
        }
        let synced = self.copy_to_clipboards();
        self.delete_selection();
        if synced {
            "Cut selection".clone_into(&mut self.status_message);
        } else {
            "Cut selection (in-app only)".clone_into(&mut self.status_message);
        }
    }

    /// Pastes an image from the OS clipboard (falling back to the in-app clipboard)
    /// as a floating selection at `(0, 0)`, auto-expanding the canvas within limits.
    pub(crate) fn paste_selection(&mut self) {
        let _ = self.paste_selection_checked(None);
    }

    /// Pastes an image from the OS or in-app clipboard at `at` (default `(0, 0)`),
    /// returning an error message if no image is available or limits are exceeded.
    pub(crate) fn paste_selection_checked(&mut self, at: Option<Point>) -> Result<(), String> {
        let origin = at.unwrap_or_else(|| Point::new(0, 0));
        let Some(patch) = self.resolve_paste_patch() else {
            return Err(self.status_message.clone());
        };

        let projected_w = self.canvas.width().max(patch.width());
        let projected_h = self.canvas.height().max(patch.height());
        if let Err(msg) = validate_canvas_budget(projected_w, projected_h, self.max_texture_side) {
            msg.clone_into(&mut self.status_message);
            return Err(msg.to_owned());
        }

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
                let msg = format!("Paste failed: {err}");
                self.status_message.clone_from(&msg);
                return Err(msg);
            }
            Some(before)
        } else {
            None
        };

        let Ok(pw) = i32::try_from(patch.width()) else {
            return Err("Pasted image width overflows coordinate bounds".to_owned());
        };
        let Ok(ph) = i32::try_from(patch.height()) else {
            return Err("Pasted image height overflows coordinate bounds".to_owned());
        };
        let bounds = SelectionRect::from_points_clamped(
            origin,
            Point::new(
                origin.x.saturating_add(pw.saturating_sub(1)),
                origin.y.saturating_add(ph.saturating_sub(1)),
            ),
            self.canvas.width(),
            self.canvas.height(),
        )
        .or_else(|| {
            SelectionRect::new(
                0,
                0,
                self.canvas.width().min(patch.width()),
                self.canvas.height().min(patch.height()),
            )
        })
        .ok_or_else(|| "Unable to compute selection bounds for pasted image".to_owned())?;

        self.tool = Tool::Select;
        self.selection = Some(ActiveSelection {
            bounds,
            floating: Some(FloatingSelection {
                origin_snapshot,
                patch,
                offset: origin,
            }),
        });
        self.texture_dirty = true;
        "Pasted selection".clone_into(&mut self.status_message);
        Ok(())
    }

    fn copy_to_clipboards(&mut self) -> bool {
        let (copied, status) = if let Some(active) = &self.selection {
            let patch = if let Some(floating) = &active.floating {
                floating.patch.clone()
            } else {
                let Some(region) = self.canvas.copy_region(active.bounds) else {
                    return false;
                };
                region
            };
            (patch, "Copied selection")
        } else {
            let Some(full_bounds) =
                SelectionRect::new(0, 0, self.canvas.width(), self.canvas.height())
            else {
                return false;
            };
            let Some(full_canvas) = self.canvas.copy_region(full_bounds) else {
                return false;
            };
            (full_canvas, "Copied canvas")
        };

        self.clipboard = Some(copied.clone());
        if self.system_clipboard.set_image(&copied).is_ok() {
            self.clipboard_sync = ClipboardSync::Synced;
            status.clone_into(&mut self.status_message);
            true
        } else {
            self.clipboard_sync = ClipboardSync::LocalOnly;
            tracing::warn!("clipboard write failed");
            self.status_message = format!("{status} (in-app only)");
            false
        }
    }

    fn resolve_paste_patch(&mut self) -> Option<SelectionBuffer> {
        if self.clipboard_sync == ClipboardSync::LocalOnly
            && let Some(local) = self.clipboard.clone()
        {
            return Some(local);
        }

        match self.system_clipboard.get_image() {
            Ok(Some(img)) => {
                self.clipboard = Some(img.clone());
                self.clipboard_sync = ClipboardSync::Synced;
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
            Err(_) => {
                tracing::warn!("clipboard read failed");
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
