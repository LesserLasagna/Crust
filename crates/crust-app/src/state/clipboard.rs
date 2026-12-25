//! Clipboard orchestration for [`PaintAppState`] across the OS and in-app buffers.

use crust_core::{Point, SelectionBuffer, SelectionRect, Tool};

#[cfg(not(target_arch = "wasm32"))]
use super::ClipboardSync;
use super::{ActiveSelection, FloatingSelection, PaintAppState};
use crate::clipboard::{ImageClipboard, validate_canvas_budget};

/// History timeline label of a committed paste.
pub(super) const PASTE_ACTION: &str = "Paste";
pub(super) const PLACE_ACTION: &str = "Place Image";

#[derive(Clone, Copy)]
struct PlacementTarget {
    origin: Point,
    geom: crust_core::PlacementGeometry,
}

impl PaintAppState {
    /// Installs the system clipboard backend (called for desktop runs and clipboard tests).
    pub(crate) fn set_clipboard_backend(&mut self, backend: Box<dyn ImageClipboard>) {
        self.system_clipboard = backend;
    }

    /// Updates the active renderer's maximum single-texture side length in pixels
    /// and clamps any untouched startup canvas that exceeds it.
    pub(crate) fn set_max_texture_side(&mut self, limit: Option<u32>) {
        self.max_texture_side = limit;
        self.recover_initial_canvas_for_texture_limit();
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
        self.remove_selection("Cut");
        if synced {
            "Cut selection".clone_into(&mut self.status_message);
        } else {
            "Cut selection (in-app only)".clone_into(&mut self.status_message);
        }
    }

    /// Pastes an image from the OS clipboard (falling back to the in-app clipboard)
    /// as a floating selection at `(0, 0)`, auto-expanding the canvas within limits.
    /// On `wasm32`, queues an asynchronous browser clipboard read instead.
    pub(crate) fn paste_selection(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = self.paste_selection_checked(None);
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.paste_web_selection();
        }
    }

    /// Pastes an image from the OS or in-app clipboard at `at` (default `(0, 0)`),
    /// returning an error message if no image is available or limits are exceeded.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn paste_selection_checked(&mut self, at: Option<Point>) -> Result<(), String> {
        self.paste_selection_with_options(at, None, None)
    }

    /// Pastes an image from the OS or in-app clipboard at `at` (default `(0, 0)`),
    /// optionally scaling to `target_size` and configuring `alpha` compositing.
    ///
    /// # Errors
    /// Returns an error if no clipboard image is available, scaling fails, or limits are exceeded.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn paste_selection_with_options(
        &mut self,
        at: Option<Point>,
        target_size: Option<(u32, u32)>,
        alpha: Option<bool>,
    ) -> Result<(), String> {
        let Some(patch) = self.resolve_paste_patch() else {
            return Err(self.status_message.clone());
        };
        self.place_pasted_patch_with_options(patch, at, target_size, alpha)
    }

    /// Validates, expands the canvas if needed, and places `patch` as a floating selection
    /// at `at` (default `(0, 0)`), preserving single-step undo and `Escape` restore semantics.
    ///
    /// # Errors
    /// Returns a human-readable error if the projected canvas exceeds pixel/memory or renderer
    /// texture limits, if `patch` dimensions overflow coordinate bounds or do not intersect the
    /// canvas at `at`, or if auto-expanding the canvas fails.
    pub(crate) fn place_pasted_patch(
        &mut self,
        patch: SelectionBuffer,
        at: Option<Point>,
    ) -> Result<(), String> {
        self.place_pasted_patch_with_options(patch, at, None, None)
    }

    /// Validates, optionally scales, expands the canvas if needed, and places `patch` as a
    /// floating selection at `at` (default `(0, 0)`).
    ///
    /// # Errors
    /// Returns a human-readable error if resizing fails or projected bounds/budget are invalid.
    pub(crate) fn place_pasted_patch_with_options(
        &mut self,
        patch: SelectionBuffer,
        at: Option<Point>,
        target_size: Option<(u32, u32)>,
        alpha: Option<bool>,
    ) -> Result<(), String> {
        let patch = if let Some((w, h)) = target_size {
            if let Err(msg) = validate_canvas_budget(w, h, self.max_texture_side) {
                msg.clone_into(&mut self.status_message);
                return Err(msg.to_owned());
            }
            patch
                .resize_stretch(w, h)
                .map_err(|err| format!("Paste resize failed: {err}"))?
        } else {
            patch
        };
        let target = self.preflight_placement(patch.width(), patch.height(), at, "Paste")?;
        let composite_alpha = alpha.unwrap_or_else(|| patch.has_transparency());
        self.place_floating_patch(
            patch,
            target,
            PASTE_ACTION,
            composite_alpha,
            "Pasted selection".to_owned(),
            "Paste",
        )
    }

    /// Resizes the active selection (lifting a stationary selection first) to `width x height`
    /// using nearest-neighbor resampling, keeping it floating for further edits or commit.
    ///
    /// # Errors
    /// Returns an error if no selection is active, or if dimensions exceed renderer/core limits.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resize_active_selection(
        &mut self,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        if self.selection.is_none() {
            return Err("No active selection".to_owned());
        }
        if let Err(msg) = validate_canvas_budget(width, height, self.max_texture_side) {
            msg.clone_into(&mut self.status_message);
            return Err(msg.to_owned());
        }
        self.lift_selection_if_stationary();
        let Some(active) = &mut self.selection else {
            return Err("No active selection".to_owned());
        };
        let Some(floating) = &mut active.floating else {
            return Err("No active selection".to_owned());
        };
        let resized = floating
            .patch
            .resize_stretch(width, height)
            .map_err(|err| format!("Selection resize failed: {err}"))?;
        floating.patch = resized;
        self.update_floating_selection_bounds();
        self.texture_dirty = true;
        self.status_message = format!("Resized selection to {width}x{height}");
        Ok(())
    }

    /// Validates, expands the canvas if needed, and places an imported [`crust_core::Canvas`]
    /// as an alpha-composited floating selection at `at` (default `(0, 0)`), preserving
    /// single-step undo and `Escape` restore semantics.
    ///
    /// # Errors
    /// Returns a human-readable error if converting the imported canvas fails, if the projected
    /// canvas exceeds pixel/memory or renderer texture limits, if dimensions overflow coordinate
    /// bounds or do not intersect the canvas at `at`, or if auto-expanding the canvas fails.
    pub(crate) fn place_imported_canvas(
        &mut self,
        imported: &crust_core::Canvas,
        at: Option<Point>,
    ) -> Result<(), String> {
        let img_w = imported.width();
        let img_h = imported.height();
        let target = self.preflight_placement(img_w, img_h, at, "Place image")?;
        let max_x = i32::try_from(img_w.saturating_sub(1))
            .map_err(|_| "Place image width overflows coordinate bounds".to_owned())?;
        let max_y = i32::try_from(img_h.saturating_sub(1))
            .map_err(|_| "Place image height overflows coordinate bounds".to_owned())?;
        let full = SelectionRect::from_points_clamped(
            Point::new(0, 0),
            Point::new(max_x, max_y),
            img_w,
            img_h,
        )
        .ok_or_else(|| "Place image failed: imported canvas is empty".to_owned())?;
        let patch = imported
            .copy_region(full)
            .ok_or_else(|| "Place image failed: unable to copy imported pixels".to_owned())?;
        self.place_floating_patch(
            patch,
            target,
            PLACE_ACTION,
            true,
            format!("Placed {img_w}x{img_h} image"),
            "Place image",
        )
    }

    fn preflight_placement(
        &mut self,
        patch_w: u32,
        patch_h: u32,
        at: Option<Point>,
        verb: &str,
    ) -> Result<PlacementTarget, String> {
        let origin = at.unwrap_or_else(|| Point::new(0, 0));
        let geom = crust_core::compute_placement_geometry(
            self.canvas.width(),
            self.canvas.height(),
            patch_w,
            patch_h,
            origin,
        )
        .map_err(|msg| format!("{verb} {msg}"))?;

        if let Err(msg) = validate_canvas_budget(
            geom.projected_width,
            geom.projected_height,
            self.max_texture_side,
        ) {
            msg.clone_into(&mut self.status_message);
            return Err(msg.to_owned());
        }

        Ok(PlacementTarget { origin, geom })
    }

    fn place_floating_patch(
        &mut self,
        patch: SelectionBuffer,
        target: PlacementTarget,
        action: &'static str,
        composite_alpha: bool,
        status: String,
        verb: &str,
    ) -> Result<(), String> {
        let PlacementTarget { origin, geom } = target;
        self.confirm_text_entry();
        self.cancel_stroke();
        self.commit_floating_selection();

        let origin_snapshot = if geom.needs_expand {
            let before = self.canvas.clone();
            if let Err(err) = self.canvas.resize(
                geom.projected_width,
                geom.projected_height,
                self.secondary_color,
            ) {
                let msg = format!("{verb} failed: {err}");
                self.status_message.clone_from(&msg);
                return Err(msg);
            }
            Some(before)
        } else {
            None
        };

        self.tool = Tool::Select;
        self.selection = Some(ActiveSelection {
            bounds: geom.bounds,
            floating: Some(FloatingSelection {
                origin_snapshot,
                patch,
                offset: origin,
                action,
                composite_alpha,
            }),
        });
        self.texture_dirty = true;
        self.status_message = status;
        Ok(())
    }

    fn extract_copy_patch(&self) -> Option<(SelectionBuffer, &'static str)> {
        if let Some(active) = &self.selection {
            let patch = if let Some(floating) = &active.floating {
                floating.patch.clone()
            } else {
                self.canvas.copy_region(active.bounds)?
            };
            Some((patch, "Copied selection"))
        } else {
            let full_bounds = SelectionRect::new(0, 0, self.canvas.width(), self.canvas.height())?;
            let full_canvas = self.canvas.copy_region(full_bounds)?;
            Some((full_canvas, "Copied canvas"))
        }
    }

    fn copy_to_clipboards(&mut self) -> bool {
        let Some((copied, status)) = self.extract_copy_patch() else {
            return false;
        };

        #[cfg(not(target_arch = "wasm32"))]
        {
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
        #[cfg(target_arch = "wasm32")]
        {
            self.copy_to_web_clipboard(&copied, status)
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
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
