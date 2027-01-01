//! Shared drawing, fill, eyedropper, and selection-command helpers on [`PaintAppState`].

use crust_core::{Color, Point, SelectionRect, ShapeParams};

#[cfg(not(target_arch = "wasm32"))]
use crust_core::{BrushTip, FillMode, ShapeKind, StrokeTool, Tool};

use super::{ActiveSelection, DragState, PaintAppState, stroke_reaches_canvas, tool_label};

/// Parameters for one-shot desktop API shape drawing.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct ShapeDrawParams {
    /// Shape primitive to draw.
    pub(crate) kind: ShapeKind,
    /// Starting canvas coordinate.
    pub(crate) from: Point,
    /// Ending canvas coordinate.
    pub(crate) to: Point,
    /// Optional stroke/primary color (defaults to active primary color).
    pub(crate) color: Option<Color>,
    /// Outline/fill rendering mode.
    pub(crate) fill_mode: FillMode,
    /// Optional fill color (defaults to active secondary color).
    pub(crate) fill_color: Option<Color>,
    /// Stroke thickness in pixels.
    pub(crate) thickness: u16,
}

/// Error returned by [`PaintAppState::try_crop_to_selection`].
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum CropSelectionError {
    /// No active selection exists.
    NoSelection,
    /// The active selection does not intersect the canvas bounds.
    OutOfBounds,
}

impl PaintAppState {
    /// Paints a single freehand stamp or line segment, lazily pushing the history snapshot on
    /// the first segment that touches the canvas.
    fn paint_stroke_segment(
        &mut self,
        from: Point,
        to: Point,
        color: Color,
        stamp_only: bool,
        pending_label: &mut Option<&'static str>,
    ) {
        if !stroke_reaches_canvas(&self.canvas, self.style, from, to) {
            return;
        }
        if let Some(label) = pending_label.take() {
            self.history.push_labeled(&self.canvas, label);
        }
        if stamp_only {
            self.canvas.draw_brush_stamp_styled(from, color, self.style);
        } else {
            self.canvas.draw_line(from, to, color, self.style);
        }
        self.texture_dirty = true;
    }

    /// Starts a freehand Pencil or Eraser stroke at `point` with `color`.
    pub(crate) fn begin_freehand_stroke(&mut self, point: Point, color: Color) {
        let mut pending_label = Some(tool_label(self.tool));
        self.paint_stroke_segment(point, point, color, true, &mut pending_label);
        self.drag = Some(DragState::Stroke {
            last_point: point,
            color,
            pending_label,
        });
    }

    /// Extends an active freehand stroke drag to `point`.
    pub(crate) fn continue_freehand_stroke(&mut self, point: Point) {
        if let Some(DragState::Stroke {
            mut last_point,
            color,
            mut pending_label,
        }) = self.drag.take()
        {
            if last_point != point {
                let from = last_point;
                last_point = point;
                self.paint_stroke_segment(from, point, color, false, &mut pending_label);
            }
            self.drag = Some(DragState::Stroke {
                last_point,
                color,
                pending_label,
            });
        }
    }

    /// Replaces the active selection with stationary `bounds` (or clears it when `None`)
    /// and marks the viewport texture dirty.
    pub(crate) fn install_selection(&mut self, bounds: Option<SelectionRect>) {
        self.selection = bounds.map(|bounds| ActiveSelection {
            bounds,
            floating: None,
        });
        self.texture_dirty = true;
    }

    /// Pushes a history snapshot labeled for `params.kind`, draws the shape, and marks texture dirty.
    pub(crate) fn commit_shape(&mut self, params: ShapeParams) {
        self.history
            .push_labeled(&self.canvas, tool_label(params.kind.to_tool()));
        self.canvas.draw_shape(params);
        self.texture_dirty = true;
    }

    /// Applies flood fill at `point` with `color` when `point` is in bounds and differs from `color`.
    pub(crate) fn flood_fill_at(&mut self, point: Point, color: Color) {
        if self
            .canvas
            .get_pixel(point.x, point.y)
            .is_some_and(|c| c != color)
        {
            self.history.push_labeled(&self.canvas, "Fill");
            let _ = self.canvas.flood_fill(point, color);
            self.texture_dirty = true;
        }
    }

    /// Samples the pixel color at `point` into the primary or secondary slot and updates status.
    pub(crate) fn pick_color_at(&mut self, point: Point, primary: bool) -> Option<Color> {
        let picked = self.canvas.pick_color(point)?;
        if primary {
            self.set_primary_color(picked);
        } else {
            self.set_secondary_color(picked);
        }
        self.status_message = format!("Picked RGB({}, {}, {})", picked.r, picked.g, picked.b);
        Some(picked)
    }

    /// Applies a one-shot polyline stroke through the shared freehand stroke lifecycle.
    ///
    /// Ends any active pointer drag (including same-tool drags) before painting so later pointer
    /// events cannot merge into the remote undo entry.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn apply_stroke(
        &mut self,
        tool: StrokeTool,
        color: Option<Color>,
        size: u16,
        tip: BrushTip,
        points: &[Point],
    ) {
        self.set_tool(tool.to_tool());
        self.cancel_stroke();
        self.drag = None;
        self.set_brush_size(size);
        self.set_brush_tip(tip);
        let Some((&first, rest)) = points.split_first() else {
            return;
        };
        let draw_color =
            color.unwrap_or_else(|| tool.default_color(self.primary_color, self.secondary_color));
        self.begin_freehand_stroke(first, draw_color);
        for &pt in rest {
            self.continue_stroke(pt);
        }
        self.end_stroke();
    }

    /// Selects the shape's tool, updates brush size, resolves colors, and commits the shape.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn apply_shape(&mut self, params: ShapeDrawParams) {
        self.set_tool(params.kind.to_tool());
        self.set_brush_size(params.thickness);
        let resolved = ShapeParams::resolve(
            params.kind,
            params.from,
            params.to,
            params.thickness,
            params.fill_mode,
            params.color,
            params.fill_color,
            self.primary_color,
            self.secondary_color,
        );
        self.commit_shape(resolved);
    }

    /// Validates bounds before selecting the Fill tool and running flood fill at `point`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn apply_flood_fill(
        &mut self,
        point: Point,
        color: Option<Color>,
    ) -> Result<(), String> {
        if !self.canvas.in_bounds(point.x, point.y) {
            return Err(format!(
                "Fill point ({}, {}) is outside canvas bounds",
                point.x, point.y
            ));
        }
        self.set_tool(Tool::Fill);
        let fill_color = color.unwrap_or(self.primary_color);
        self.flood_fill_at(point, fill_color);
        Ok(())
    }

    /// Validates bounds before selecting the Eyedropper tool and sampling `point`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn apply_eyedropper(&mut self, point: Point, primary: bool) -> Option<Color> {
        if !self.canvas.in_bounds(point.x, point.y) {
            return None;
        }
        self.set_tool(Tool::Eyedropper);
        self.pick_color_at(point, primary)
    }

    /// Sets the active selection to the clamped intersection of `(x, y, width, height)` with the
    /// canvas, transitioning through `set_tool(Tool::Select)` and committing any pending text or
    /// floating selection first.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn set_selection_rect(
        &mut self,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    ) -> Result<(), &'static str> {
        let w_i64 = i64::from(width);
        let h_i64 = i64::from(height);
        let end_x =
            i32::try_from(i64::from(x).saturating_add(w_i64).saturating_sub(1)).unwrap_or(i32::MAX);
        let end_y =
            i32::try_from(i64::from(y).saturating_add(h_i64).saturating_sub(1)).unwrap_or(i32::MAX);
        let bounds = SelectionRect::from_points_clamped(
            Point::new(x, y),
            Point::new(end_x, end_y),
            self.canvas.width(),
            self.canvas.height(),
        )
        .ok_or("Selection rectangle does not intersect the canvas")?;

        self.set_tool(Tool::Select);
        // When already in Tool::Select, set_tool does not commit a floating selection
        // or clear an active drag, so enforce the same boundary explicitly.
        self.confirm_text_entry();
        self.cancel_stroke();
        self.commit_floating_selection();
        self.install_selection(Some(bounds));
        Ok(())
    }

    /// Validates that an active selection exists and intersects the canvas, then crops to it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn try_crop_to_selection(&mut self) -> Result<(), CropSelectionError> {
        let Some((sx, sy, sw, sh)) = self.selection_outline_rect() else {
            return Err(CropSelectionError::NoSelection);
        };
        let ex =
            i32::try_from(sx.saturating_add(i64::from(sw)).saturating_sub(1)).unwrap_or(i32::MAX);
        let ey =
            i32::try_from(sy.saturating_add(i64::from(sh)).saturating_sub(1)).unwrap_or(i32::MAX);
        let intersects = SelectionRect::from_points_clamped(
            Point::new(
                i32::try_from(sx).unwrap_or(i32::MIN),
                i32::try_from(sy).unwrap_or(i32::MIN),
            ),
            Point::new(ex, ey),
            self.canvas.width(),
            self.canvas.height(),
        )
        .is_some();
        if !intersects {
            return Err(CropSelectionError::OutOfBounds);
        }
        self.crop_to_selection();
        Ok(())
    }
}
