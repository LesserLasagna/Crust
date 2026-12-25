//! Interactive 8-point selection resize handles and live nearest-neighbor preview state.

use crust_core::{MAX_PNG_DIMENSION, Point, SelectionBuffer};

use super::{ActiveModal, PaintAppState};
use crate::clipboard::validate_canvas_budget;

/// Interactive corner or edge resize handle on an active or floating selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum SelectionResizeHandle {
    /// Top-left corner handle (pins bottom-right).
    NorthWest,
    /// Top edge handle (pins bottom edge).
    North,
    /// Top-right corner handle (pins bottom-left).
    NorthEast,
    /// Right edge handle (pins left edge).
    East,
    /// Bottom-right corner handle (pins top-left).
    SouthEast,
    /// Bottom edge handle (pins top edge).
    South,
    /// Bottom-left corner handle (pins top-right).
    SouthWest,
    /// Left edge handle (pins right edge).
    West,
}

impl SelectionResizeHandle {
    const fn has_west(self) -> bool {
        matches!(self, Self::NorthWest | Self::West | Self::SouthWest)
    }

    const fn has_east(self) -> bool {
        matches!(self, Self::NorthEast | Self::East | Self::SouthEast)
    }

    const fn has_north(self) -> bool {
        matches!(self, Self::NorthWest | Self::North | Self::NorthEast)
    }

    const fn has_south(self) -> bool {
        matches!(self, Self::SouthWest | Self::South | Self::SouthEast)
    }
}

/// Active interactive selection resize drag preview.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct SelectionResizeDrag {
    /// Handle being dragged.
    pub(crate) handle: SelectionResizeHandle,
    /// Pre-drag top-left coordinate of the floating selection.
    pub(crate) start_offset: Point,
    /// Pre-drag selection width in pixels.
    pub(crate) start_width: u32,
    /// Pre-drag selection height in pixels.
    pub(crate) start_height: u32,
    /// Live preview top-left coordinate in canvas space.
    pub(crate) preview_offset: Point,
    /// Live preview width in pixels.
    pub(crate) preview_width: u32,
    /// Live preview height in pixels.
    pub(crate) preview_height: u32,
    /// Cached resampled preview buffer matching `(preview_width, preview_height)`.
    pub(crate) preview_patch: SelectionBuffer,
}

fn clamp_dim_i64(value: i64) -> u32 {
    u32::try_from(value.clamp(1, i64::from(MAX_PNG_DIMENSION))).unwrap_or(1)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped strictly to 1.0..=MAX_PNG_DIMENSION"
)]
fn clamp_dim_f64(value: f64, fallback: u32) -> u32 {
    if !value.is_finite() {
        return fallback;
    }
    let rounded = value.round();
    if rounded <= 1.0 {
        return 1;
    }
    if rounded >= f64::from(MAX_PNG_DIMENSION) {
        return MAX_PNG_DIMENSION;
    }
    rounded as u32
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "rounded finite canvas coordinate is clamped into i32::MIN..=i32::MAX"
)]
const fn round_to_i64(value: f32, fallback: i64) -> i64 {
    if !value.is_finite() {
        return fallback;
    }
    (value as f64)
        .round()
        .clamp(i32::MIN as f64, i32::MAX as f64) as i64
}

fn clamp_i64_to_i32(value: i64) -> i32 {
    i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
}

fn compute_target_rect(
    drag: &SelectionResizeDrag,
    canvas_x: f32,
    canvas_y: f32,
    lock_aspect: bool,
) -> (Point, u32, u32) {
    let start_x = i64::from(drag.start_offset.x);
    let start_y = i64::from(drag.start_offset.y);
    let start_w = i64::from(drag.start_width);
    let start_h = i64::from(drag.start_height);
    let right_edge = start_x + start_w;
    let bottom_edge = start_y + start_h;

    let pointer_x = round_to_i64(canvas_x, right_edge);
    let pointer_y = round_to_i64(canvas_y, bottom_edge);

    let mut new_w = if drag.handle.has_east() {
        clamp_dim_i64(pointer_x - start_x)
    } else if drag.handle.has_west() {
        clamp_dim_i64(right_edge - pointer_x)
    } else {
        drag.start_width
    };

    let mut new_h = if drag.handle.has_south() {
        clamp_dim_i64(pointer_y - start_y)
    } else if drag.handle.has_north() {
        clamp_dim_i64(bottom_edge - pointer_y)
    } else {
        drag.start_height
    };

    if lock_aspect && drag.start_width > 0 && drag.start_height > 0 {
        let sw = f64::from(drag.start_width);
        let sh = f64::from(drag.start_height);
        let horiz = drag.handle.has_east() || drag.handle.has_west();
        let vert = drag.handle.has_north() || drag.handle.has_south();
        if horiz && !vert {
            new_h = clamp_dim_f64(f64::from(new_w) * sh / sw, drag.start_height);
        } else if vert && !horiz {
            new_w = clamp_dim_f64(f64::from(new_h) * sw / sh, drag.start_width);
        } else {
            let rel_w = (f64::from(new_w) - sw).abs() / sw;
            let rel_h = (f64::from(new_h) - sh).abs() / sh;
            if rel_w >= rel_h {
                new_h = clamp_dim_f64(f64::from(new_w) * sh / sw, drag.start_height);
            } else {
                new_w = clamp_dim_f64(f64::from(new_h) * sw / sh, drag.start_width);
            }
        }
    }

    let new_x = if drag.handle.has_west() {
        clamp_i64_to_i32(right_edge - i64::from(new_w))
    } else {
        drag.start_offset.x
    };
    let new_y = if drag.handle.has_north() {
        clamp_i64_to_i32(bottom_edge - i64::from(new_h))
    } else {
        drag.start_offset.y
    };

    (Point::new(new_x, new_y), new_w, new_h)
}

impl PaintAppState {
    /// Begins an interactive selection resize drag on `handle`, lifting a stationary selection
    /// if needed. Inert while a modal or text entry is active.
    pub(crate) fn begin_selection_resize(&mut self, handle: SelectionResizeHandle) {
        if self.modal != ActiveModal::None || self.text_entry.is_some() || self.selection.is_none()
        {
            return;
        }
        self.lift_selection_if_stationary();
        let Some(floating) = self.selection.as_ref().and_then(|s| s.floating.as_ref()) else {
            return;
        };
        let w = floating.patch.width();
        let h = floating.patch.height();
        self.selection_resize_drag = Some(SelectionResizeDrag {
            handle,
            start_offset: floating.offset,
            start_width: w,
            start_height: h,
            preview_offset: floating.offset,
            preview_width: w,
            preview_height: h,
            preview_patch: floating.patch.clone(),
        });
        self.texture_dirty = true;
    }

    /// Updates the live nearest-neighbor preview of an active selection resize handle drag.
    pub(crate) fn update_selection_resize(
        &mut self,
        canvas_x: f32,
        canvas_y: f32,
        lock_aspect: bool,
    ) {
        let Some(drag) = &self.selection_resize_drag else {
            return;
        };
        let (new_offset, new_w, new_h) = compute_target_rect(drag, canvas_x, canvas_y, lock_aspect);
        if validate_canvas_budget(new_w, new_h, self.max_texture_side).is_err() {
            return;
        }
        let size_changed = new_w != drag.preview_width || new_h != drag.preview_height;
        let offset_changed = new_offset != drag.preview_offset;
        if !size_changed && !offset_changed {
            return;
        }
        let next_patch = if size_changed {
            let Some(floating) = self.selection.as_ref().and_then(|s| s.floating.as_ref()) else {
                return;
            };
            let Ok(resized) = floating.patch.resize_stretch(new_w, new_h) else {
                return;
            };
            Some(resized)
        } else {
            None
        };
        if let Some(drag_mut) = &mut self.selection_resize_drag {
            drag_mut.preview_offset = new_offset;
            drag_mut.preview_width = new_w;
            drag_mut.preview_height = new_h;
            if let Some(patch) = next_patch {
                drag_mut.preview_patch = patch;
            }
            self.texture_dirty = true;
        }
    }

    /// Finalizes an active selection resize drag into the floating selection without pushing
    /// history, leaving the selection floating for further edits, commit, or `Escape` cancel.
    pub(crate) fn commit_selection_resize(&mut self) {
        let Some(drag) = self.selection_resize_drag.take() else {
            return;
        };
        let changed = drag.preview_width != drag.start_width
            || drag.preview_height != drag.start_height
            || drag.preview_offset != drag.start_offset;
        if let Some(floating) = self.selection.as_mut().and_then(|s| s.floating.as_mut()) {
            floating.patch = drag.preview_patch;
            floating.offset = drag.preview_offset;
        }
        self.update_floating_selection_bounds();
        self.texture_dirty = true;
        if changed {
            self.status_message = format!(
                "Resized selection to {}x{}",
                drag.preview_width, drag.preview_height
            );
        }
    }
}
