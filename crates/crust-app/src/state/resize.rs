//! Interactive canvas edge/corner resize handles and resize modal state transitions.

use crust_core::{Canvas, MAX_PNG_DIMENSION, ResizeMode};

use super::{ActiveModal, PaintAppState, parse_dimensions};

/// Interactive canvas edge or corner resize handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum ResizeHandle {
    /// Right edge handle (adjusts width only).
    Right,
    /// Bottom edge handle (adjusts height only).
    Bottom,
    /// Bottom-right corner handle (adjusts width and height).
    BottomRight,
}

/// Active interactive canvas resize drag preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct CanvasResizeDrag {
    /// Handle being dragged.
    pub(crate) handle: ResizeHandle,
    /// Live preview width in canvas pixels (`1..=MAX_PNG_DIMENSION`).
    pub(crate) preview_width: u32,
    /// Live preview height in canvas pixels (`1..=MAX_PNG_DIMENSION`).
    pub(crate) preview_height: u32,
}

/// Parses a single positive integer dimension within `1..=MAX_PNG_DIMENSION`.
fn parse_positive_dim(text: &str) -> Option<u32> {
    let val: u32 = text.trim().parse().ok()?;
    (1..=MAX_PNG_DIMENSION).contains(&val).then_some(val)
}

/// Parses and validates width and height inputs against `1..=MAX_PNG_DIMENSION`.
pub(super) fn parse_bounded_dimensions(
    width_text: &str,
    height_text: &str,
) -> Result<(u32, u32), String> {
    let (w, h) = parse_dimensions(width_text, height_text)?;
    if w > MAX_PNG_DIMENSION || h > MAX_PNG_DIMENSION {
        return Err(format!(
            "Width and height must be at most {MAX_PNG_DIMENSION} pixels"
        ));
    }
    Ok((w, h))
}

/// Rounds and clamps a canvas coordinate to `1..=MAX_PNG_DIMENSION`, preserving `fallback` for
/// non-finite values.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "MAX_PNG_DIMENSION (16_384) fits exactly in f32 and rounded is clamped strictly inside (1.0, 16384.0)"
)]
fn clamp_preview_dim(value: f32, fallback: u32) -> u32 {
    if !value.is_finite() {
        return fallback;
    }
    let rounded = value.round();
    if rounded <= 1.0 {
        return 1;
    }
    if rounded >= MAX_PNG_DIMENSION as f32 {
        return MAX_PNG_DIMENSION;
    }
    rounded as u32
}

/// Computes an aspect-locked integer dimension rounded and clamped to `1..=MAX_PNG_DIMENSION`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "result is finite, rounded, and clamped strictly inside (1.0, MAX_PNG_DIMENSION)"
)]
fn scale_clamped_dim(value: f64) -> Option<u32> {
    if !value.is_finite() {
        return None;
    }
    let rounded = value.round();
    if rounded <= 1.0 {
        return Some(1);
    }
    if rounded >= f64::from(MAX_PNG_DIMENSION) {
        return Some(MAX_PNG_DIMENSION);
    }
    Some(rounded as u32)
}

impl PaintAppState {
    /// Begins an interactive canvas resize drag on `handle` (inert while any modal is open).
    pub(crate) fn begin_canvas_resize(&mut self, handle: ResizeHandle) {
        if self.modal != ActiveModal::None {
            return;
        }
        self.resize_drag = Some(CanvasResizeDrag {
            handle,
            preview_width: self.canvas.width(),
            preview_height: self.canvas.height(),
        });
    }

    /// Updates the live preview dimensions of an active handle drag without mutating the canvas.
    pub(crate) fn update_canvas_resize(&mut self, canvas_x: f32, canvas_y: f32) {
        let Some(drag) = &mut self.resize_drag else {
            return;
        };
        if matches!(drag.handle, ResizeHandle::Right | ResizeHandle::BottomRight) {
            drag.preview_width = clamp_preview_dim(canvas_x, drag.preview_width);
        }
        if matches!(
            drag.handle,
            ResizeHandle::Bottom | ResizeHandle::BottomRight
        ) {
            drag.preview_height = clamp_preview_dim(canvas_y, drag.preview_height);
        }
    }

    /// Commits an active interactive resize drag as a single undoable `Crop / Extend` resize.
    /// Releasing at unchanged dimensions is a clean no-op.
    pub(crate) fn commit_canvas_resize(&mut self) {
        let Some(drag) = self.resize_drag.take() else {
            return;
        };
        let (new_w, new_h) = (drag.preview_width, drag.preview_height);
        if new_w == self.canvas.width() && new_h == self.canvas.height() {
            return;
        }
        if let Err(err) = Canvas::validate_dimensions(new_w, new_h) {
            self.status_message = format!("Resize failed: {err}");
            return;
        }
        self.confirm_text_entry();
        self.cancel_stroke();
        self.commit_floating_selection();
        self.selection = None;
        let before = self.canvas.clone();
        match self.canvas.resize(new_w, new_h, self.secondary_color) {
            Ok(()) => {
                self.history.push_labeled(&before, "Resize Canvas");
                self.texture_dirty = true;
                self.status_message = format!("Resized canvas to {new_w}x{new_h}");
            }
            Err(err) => {
                self.status_message = format!("Resize failed: {err}");
            }
        }
    }

    /// Cancels any active interactive resize drag without mutating canvas, history, or selection.
    pub(crate) const fn cancel_canvas_resize(&mut self) {
        self.resize_drag = None;
    }

    /// Opens the Resize Canvas modal initialized with current canvas dimensions.
    pub(crate) fn open_resize_modal(&mut self) {
        self.pending_after_save = None;
        self.cancel_canvas_resize();
        self.cancel_stroke();
        let w = self.canvas.width();
        let h = self.canvas.height();
        self.modal = ActiveModal::ResizeCanvas {
            width_text: w.to_string(),
            height_text: h.to_string(),
            mode: ResizeMode::Crop,
            lock_aspect: false,
            aspect_ratio: f64::from(w) / f64::from(h.max(1)),
            error: None,
        };
    }

    /// Borrows the aspect-ratio fields of an open `ResizeCanvas` modal.
    fn with_resize_modal_aspect(
        &mut self,
        f: impl FnOnce(&mut String, &mut String, &mut bool, &mut f64),
    ) {
        if let ActiveModal::ResizeCanvas {
            width_text,
            height_text,
            lock_aspect,
            aspect_ratio,
            ..
        } = &mut self.modal
        {
            f(width_text, height_text, lock_aspect, aspect_ratio);
        }
    }

    /// Toggles aspect-ratio locking in the Resize Canvas modal. When turning lock on,
    /// refreshes the locked ratio from the current valid parsed dimensions if both parse.
    pub(crate) fn set_resize_lock_aspect(&mut self, locked: bool) {
        self.with_resize_modal_aspect(|width_text, height_text, lock_aspect, aspect_ratio| {
            if locked
                && !*lock_aspect
                && let (Some(w), Some(h)) = (
                    parse_positive_dim(width_text),
                    parse_positive_dim(height_text),
                )
            {
                *aspect_ratio = f64::from(w) / f64::from(h);
            }
            *lock_aspect = locked;
        });
    }

    /// Updates the paired dimension in the Resize Canvas modal to maintain `aspect_ratio`.
    fn sync_resize_axis(&mut self, from_width: bool) {
        self.with_resize_modal_aspect(|width_text, height_text, lock_aspect, aspect_ratio| {
            if !*lock_aspect || !aspect_ratio.is_finite() || *aspect_ratio <= 0.0 {
                return;
            }
            let (source, target, scale) = if from_width {
                (width_text.as_str(), height_text, 1.0 / *aspect_ratio)
            } else {
                (height_text.as_str(), width_text, *aspect_ratio)
            };
            if let Some(val) = parse_positive_dim(source)
                && let Some(paired) = scale_clamped_dim(f64::from(val) * scale)
            {
                *target = paired.to_string();
            }
        });
    }

    /// Updates `height_text` to match `width_text` when aspect-ratio lock is active and valid.
    pub(crate) fn sync_resize_width(&mut self) {
        self.sync_resize_axis(true);
    }

    /// Updates `width_text` to match `height_text` when aspect-ratio lock is active and valid.
    pub(crate) fn sync_resize_height(&mut self) {
        self.sync_resize_axis(false);
    }

    /// Validates and confirms the Resize Canvas modal, pushing one history entry only on actual resize.
    pub(crate) fn confirm_resize_canvas(&mut self) {
        let (new_w, new_h, mode) = {
            let ActiveModal::ResizeCanvas {
                width_text,
                height_text,
                mode,
                error,
                ..
            } = &mut self.modal
            else {
                return;
            };
            match parse_bounded_dimensions(width_text, height_text) {
                Ok((w, h)) => {
                    if let Err(err) = Canvas::validate_dimensions(w, h) {
                        *error = Some(err.to_string());
                        return;
                    }
                    (w, h, *mode)
                }
                Err(msg) => {
                    *error = Some(msg);
                    return;
                }
            }
        };

        if new_w == self.canvas.width() && new_h == self.canvas.height() {
            self.modal = ActiveModal::None;
            return;
        }

        self.confirm_text_entry();
        self.cancel_stroke();
        self.commit_floating_selection();
        self.selection = None;
        let before = self.canvas.clone();
        let result = match mode {
            ResizeMode::Crop => self.canvas.resize(new_w, new_h, self.secondary_color),
            ResizeMode::Stretch => self.canvas.resize_stretch(new_w, new_h),
        };
        match result {
            Ok(()) => {
                self.history.push_labeled(&before, "Resize Canvas");
                self.drag = None;
                self.resize_drag = None;
                self.text_entry = None;
                self.texture_dirty = true;
                self.modal = ActiveModal::None;
                self.status_message = format!("Resized canvas to {new_w}x{new_h}");
            }
            Err(err) => {
                if let ActiveModal::ResizeCanvas { error, .. } = &mut self.modal {
                    *error = Some(err.to_string());
                }
            }
        }
    }
}
