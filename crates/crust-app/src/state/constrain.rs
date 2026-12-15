//! `Shift` shape constraints for `Line`, `Rect`, and `Ellipse` drags on [`PaintAppState`].

use crust_core::{Point, Tool, constrain_shape_end};

use super::{DragState, PaintAppState};

impl PaintAppState {
    /// Records whether `Shift` is held. Returns `true`, and marks the texture dirty, when
    /// the value changed during an active shape drag so the live preview must be redrawn.
    pub(crate) const fn set_shape_constraint(&mut self, held: bool) -> bool {
        if self.constrain_shapes == held {
            return false;
        }
        self.constrain_shapes = held;
        let refresh = matches!(self.drag, Some(DragState::Shape { .. }));
        if refresh {
            self.texture_dirty = true;
        }
        refresh
    }

    /// Returns the endpoint used to preview and commit a shape drag from `start` to
    /// `current`, constrained by [`constrain_shape_end`] while `Shift` is held.
    #[must_use]
    pub(crate) fn shape_end(&self, tool: Tool, start: Point, current: Point) -> Point {
        if self.constrain_shapes {
            constrain_shape_end(tool, start, current)
        } else {
            current
        }
    }
}
