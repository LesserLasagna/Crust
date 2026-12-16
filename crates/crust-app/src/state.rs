//! Pure-Rust application state, tool dispatch, modals, and shortcuts for Crust.

use std::path::PathBuf;

use crate::telemetry::{self, Event};
use crust_core::{
    Canvas, Color, DEFAULT_FONT_SIZE, History, Point, SelectionBuffer, SelectionRect, StrokeStyle,
    Tool,
};

/// Default canvas width in pixels on startup.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const DEFAULT_CANVAS_WIDTH: u32 = 800;
/// Default canvas height in pixels on startup.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const DEFAULT_CANVAS_HEIGHT: u32 = 600;
/// Minimum supported viewport zoom factor (`25%`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const MIN_ZOOM: f32 = 0.25;
/// Maximum supported viewport zoom factor (`1600%`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const MAX_ZOOM: f32 = 16.0;
/// Default viewport zoom factor (`100%`).
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const DEFAULT_ZOOM: f32 = 1.0;
/// Minimum brush/stroke diameter in pixels.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const MIN_BRUSH_SIZE: u16 = 1;
/// Maximum brush/stroke diameter in pixels.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const MAX_BRUSH_SIZE: u16 = 64;
/// Quick-select brush diameter presets.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const BRUSH_PRESETS: [u16; 6] = [1, 2, 4, 8, 16, 32];
/// Ordered viewport zoom presets.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const ZOOM_PRESETS: [f32; 7] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

/// Mouse button used for a canvas interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum PointerButton {
    /// Primary button (typically left click; selects foreground color).
    Primary,
    /// Secondary button (typically right click; selects background color).
    Secondary,
}

/// Active pointer drag state on the canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum DragState {
    /// Freehand Pencil or Eraser stroke committed incrementally.
    Stroke {
        /// Last canvas coordinate painted during this stroke.
        last_point: Point,
        /// Color applied by this stroke.
        color: Color,
    },
    /// Deferred shape preview (`Line`, `Rect`, `Ellipse`) committed on release.
    Shape {
        /// Shape tool being previewed.
        tool: Tool,
        /// Drag origin in canvas coordinates.
        start: Point,
        /// Current pointer endpoint in canvas coordinates.
        current: Point,
        /// Color used for the shape preview and final commit.
        color: Color,
    },
    /// Marquee drag defining a new [`SelectionRect`].
    SelectMarquee {
        /// Drag origin in canvas coordinates.
        start: Point,
        /// Current pointer endpoint in canvas coordinates.
        current: Point,
        /// Whether an earlier selection existed when this marquee drag started.
        had_selection: bool,
    },
    /// Drag moving an active selection (lifting pixels on first movement).
    MoveSelection {
        /// Previous pointer coordinate in canvas space.
        last_point: Point,
    },
}

/// Uncommitted floating pixel patch being moved or pasted.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct FloatingSelection {
    /// Pre-lift canvas snapshot for single-step undo and `Escape` restore (`None` for paste).
    pub(crate) origin_snapshot: Option<Canvas>,
    /// Floating RGBA8 pixel patch.
    pub(crate) patch: SelectionBuffer,
    /// Current top-left canvas coordinate of `patch`.
    pub(crate) offset: Point,
}

/// Active rectangular selection bounds and optional floating pixel payload.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct ActiveSelection {
    /// Clamped bounding rectangle on the canvas.
    pub(crate) bounds: SelectionRect,
    /// Floating pixel buffer while lifted or pasted prior to commit.
    pub(crate) floating: Option<FloatingSelection>,
}

/// Deferred document action waiting on unsaved-changes confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum PendingAction {
    /// Open the New Canvas modal.
    NewCanvas,
    /// Open the Open PNG modal.
    OpenPath,
    /// Close the application window.
    Quit,
}

/// Currently open modal dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum ActiveModal {
    /// No modal dialog open.
    None,
    /// Confirmation prompt shown before discarding unsaved edits.
    ConfirmUnsaved {
        /// Deferred action to execute after saving or discarding.
        action: PendingAction,
    },
    /// New canvas dimension prompt.
    NewCanvas {
        /// Width input text.
        width_text: String,
        /// Height input text.
        height_text: String,
        /// Validation error shown inside the dialog, if any.
        error: Option<String>,
    },
    /// Resize canvas dimension prompt.
    ResizeCanvas {
        /// New width input text.
        width_text: String,
        /// New height input text.
        height_text: String,
        /// Validation error shown inside the dialog, if any.
        error: Option<String>,
    },
    /// Open PNG file path prompt.
    OpenPath {
        /// File path input text.
        path_text: String,
        /// Validation or I/O error shown inside the dialog, if any.
        error: Option<String>,
    },
    /// Save As PNG file path prompt.
    SaveAsPath {
        /// File path input text.
        path_text: String,
        /// Validation or I/O error shown inside the dialog, if any.
        error: Option<String>,
    },
}

/// Semantic commands triggered by keyboard shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum ShortcutCommand {
    /// Undo the last canvas edit.
    Undo,
    /// Redo the last undone canvas edit.
    Redo,
    /// Save to the active path, or open Save As if untitled.
    Save,
    /// Open the Save As modal.
    SaveAs,
    /// Open the Open file modal.
    Open,
    /// Open the New Canvas modal.
    New,
    /// Switch the active drawing tool.
    SelectTool(Tool),
    /// Decrease brush size by 1 px.
    DecreaseBrushSize,
    /// Increase brush size by 1 px.
    IncreaseBrushSize,
    /// Step zoom in to the next preset.
    ZoomIn,
    /// Step zoom out to the previous preset.
    ZoomOut,
    /// Reset zoom to `100%`.
    ResetZoom,
    /// Cut the active selection to the in-app clipboard.
    Cut,
    /// Copy the active selection to the in-app clipboard.
    Copy,
    /// Paste the in-app clipboard as a floating selection at `(0, 0)`.
    Paste,
    /// Delete the active selection (fills stationary region with `secondary_color`).
    DeleteSelection,
    /// Confirm and commit any open text entry or active floating selection (`Enter`).
    ConfirmSelection,
    /// Close an open modal, or cancel an open text entry, shape drag, or floating selection.
    CancelOrCloseModal,
}

/// Converts a finite float coordinate inside `[-1e8, 1e8]` via `.floor()` to `i32`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "value is finite, floored, and range-checked within [-100_000_000.0, 100_000_000.0]"
)]
fn finite_floor_to_i32(value: f32) -> Option<i32> {
    if !value.is_finite() {
        return None;
    }
    let floored = value.floor();
    if !(-100_000_000.0..=100_000_000.0).contains(&floored) {
        return None;
    }
    Some(floored as i32)
}

/// Parses positive width and height dimension fields from modal text inputs.
fn parse_dimensions(width_text: &str, height_text: &str) -> Result<(u32, u32), String> {
    let w: u32 = width_text
        .trim()
        .parse()
        .map_err(|_| "Width must be a positive integer".to_owned())?;
    let h: u32 = height_text
        .trim()
        .parse()
        .map_err(|_| "Height must be a positive integer".to_owned())?;
    if w == 0 || h == 0 {
        return Err("Width and height must be greater than zero".to_owned());
    }
    Ok((w, h))
}

/// Returns a human-readable label for a [`Tool`].
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) const fn tool_label(tool: Tool) -> &'static str {
    match tool {
        Tool::Pencil => "Pencil",
        Tool::Eraser => "Eraser",
        Tool::Fill => "Fill",
        Tool::Line => "Line",
        Tool::Rect => "Rect",
        Tool::Ellipse => "Ellipse",
        Tool::Eyedropper => "Eyedropper",
        Tool::Select => "Select",
        Tool::Text => "Text",
    }
}

/// Complete testable state for the Crust paint application.
#[derive(Debug)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct PaintAppState {
    /// Committed pixel canvas.
    pub(crate) canvas: Canvas,
    /// Bounded undo/redo snapshot history.
    pub(crate) history: History,
    /// Currently selected tool.
    pub(crate) tool: Tool,
    /// Current stroke size and shape fill mode.
    pub(crate) style: StrokeStyle,
    /// Primary (foreground) drawing color.
    pub(crate) primary_color: Color,
    /// Secondary (background / eraser) drawing color.
    pub(crate) secondary_color: Color,
    /// Current viewport zoom factor.
    pub(crate) zoom: f32,
    /// Active document file path, if saved or loaded from disk.
    pub(crate) active_path: Option<PathBuf>,
    /// Latest status message shown in the bottom bar.
    pub(crate) status_message: String,
    /// Current pointer coordinates in canvas space when inside bounds.
    pub(crate) cursor_pos: Option<Point>,
    /// Currently visible modal dialog.
    pub(crate) modal: ActiveModal,
    /// Deferred action waiting for an untitled `Save As` completion.
    pub(crate) pending_after_save: Option<PendingAction>,
    /// Active drag interaction, if any.
    pub(crate) drag: Option<DragState>,
    /// Active rectangular selection (and optional floating payload), if any.
    pub(crate) selection: Option<ActiveSelection>,
    /// In-app RGBA8 clipboard buffer populated by `Copy` / `Cut`.
    pub(crate) clipboard: Option<SelectionBuffer>,
    /// Whether the GPU canvas texture needs re-upload.
    pub(crate) texture_dirty: bool,
    /// Set to `true` when the user triggers Quit.
    pub(crate) should_quit: bool,
    /// Whether `Shift` is held, constraining `Line`, `Rect`, and `Ellipse` drags.
    pub(crate) constrain_shapes: bool,
    /// Open Text tool entry awaiting commit or cancel, if any.
    pub(crate) text_entry: Option<text::TextEntry>,
    /// Monotonic counter used to assign distinct IDs to each [`text::TextEntry`].
    next_text_entry_id: u64,
    /// Text tool font size in pixels (a multiple of 8 in `8..=128`).
    pub(crate) font_size: u32,
    /// Reusable scratch buffer for live shape previews.
    preview_buf: Vec<u8>,
}

impl Default for PaintAppState {
    fn default() -> Self {
        Self::new()
    }
}

impl PaintAppState {
    /// Creates a new default `800x600` white paint workspace.
    #[must_use]
    pub(crate) fn new() -> Self {
        #[expect(
            clippy::expect_used,
            reason = "DEFAULT_CANVAS_WIDTH x DEFAULT_CANVAS_HEIGHT is a compile-time valid non-zero canvas size"
        )]
        let canvas = Canvas::new(DEFAULT_CANVAS_WIDTH, DEFAULT_CANVAS_HEIGHT, Color::WHITE)
            .expect("default 800x600 canvas dimensions are valid");
        Self::with_canvas(canvas)
    }

    /// Creates a [`PaintAppState`] backed by `canvas` (used in tests and initialization).
    #[must_use]
    pub(crate) fn with_canvas(canvas: Canvas) -> Self {
        Self {
            canvas,
            history: History::default(),
            tool: Tool::Pencil,
            style: StrokeStyle::default(),
            primary_color: Color::BLACK,
            secondary_color: Color::WHITE,
            zoom: DEFAULT_ZOOM,
            active_path: None,
            status_message: "Ready".to_owned(),
            cursor_pos: None,
            modal: ActiveModal::None,
            pending_after_save: None,
            drag: None,
            selection: None,
            clipboard: None,
            texture_dirty: true,
            should_quit: false,
            constrain_shapes: false,
            text_entry: None,
            next_text_entry_id: 1,
            font_size: DEFAULT_FONT_SIZE,
            preview_buf: Vec::new(),
        }
    }

    /// Switches the active tool, committing any open text entry and any active floating
    /// selection when switching to another tool, and cancelling any active drag preview.
    pub(crate) fn set_tool(&mut self, tool: Tool) {
        if tool != self.tool {
            self.confirm_text_entry();
            self.cancel_stroke();
            self.commit_floating_selection();
        }
        self.tool = tool;
        self.status_message = format!("Tool: {}", tool_label(tool));
        telemetry::record(Event::Tool, true, std::time::Duration::ZERO);
    }

    /// Sets brush/stroke diameter clamped to `[MIN_BRUSH_SIZE, MAX_BRUSH_SIZE]`.
    pub(crate) fn set_brush_size(&mut self, size: u16) {
        self.style.size = size.clamp(MIN_BRUSH_SIZE, MAX_BRUSH_SIZE);
    }

    /// Increases brush diameter by 1 px up to [`MAX_BRUSH_SIZE`].
    pub(crate) fn increment_brush_size(&mut self) {
        self.set_brush_size(self.style.size.saturating_add(1));
    }

    /// Decreases brush diameter by 1 px down to [`MIN_BRUSH_SIZE`].
    pub(crate) fn decrement_brush_size(&mut self) {
        self.set_brush_size(self.style.size.saturating_sub(1));
    }

    /// Toggles filled vs. outline rendering for `Rect` and `Ellipse`.
    pub(crate) const fn set_filled(&mut self, filled: bool) {
        self.style.filled = filled;
    }

    /// Sets the primary (foreground) color, refreshing any open text preview if it changed.
    pub(crate) const fn set_primary_color(&mut self, color: Color) {
        let changed = self.primary_color.r != color.r
            || self.primary_color.g != color.g
            || self.primary_color.b != color.b
            || self.primary_color.a != color.a;
        self.primary_color = color;
        if changed && self.text_entry.is_some() {
            self.texture_dirty = true;
        }
    }

    /// Sets the secondary (background / eraser) color.
    pub(crate) const fn set_secondary_color(&mut self, color: Color) {
        self.secondary_color = color;
    }

    /// Swaps primary and secondary colors, refreshing any open text preview if primary changed.
    pub(crate) const fn swap_colors(&mut self) {
        let changed = self.primary_color.r != self.secondary_color.r
            || self.primary_color.g != self.secondary_color.g
            || self.primary_color.b != self.secondary_color.b
            || self.primary_color.a != self.secondary_color.a;
        std::mem::swap(&mut self.primary_color, &mut self.secondary_color);
        if changed && self.text_entry.is_some() {
            self.texture_dirty = true;
        }
    }

    /// Sets the viewport zoom, resetting non-finite values to `DEFAULT_ZOOM`
    /// and clamping finite values to `[MIN_ZOOM, MAX_ZOOM]`.
    pub(crate) const fn set_zoom(&mut self, zoom: f32) {
        if zoom.is_finite() {
            self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        } else {
            self.zoom = DEFAULT_ZOOM;
        }
    }

    /// Steps zoom in to the next preset in [`ZOOM_PRESETS`].
    pub(crate) fn zoom_in(&mut self) {
        let next = ZOOM_PRESETS
            .iter()
            .copied()
            .find(|&preset| preset > self.zoom)
            .unwrap_or(MAX_ZOOM);
        self.set_zoom(next);
    }

    /// Steps zoom out to the previous preset in [`ZOOM_PRESETS`].
    pub(crate) fn zoom_out(&mut self) {
        let prev = ZOOM_PRESETS
            .iter()
            .rev()
            .copied()
            .find(|&preset| preset < self.zoom)
            .unwrap_or(MIN_ZOOM);
        self.set_zoom(prev);
    }

    /// Resets zoom to `100%` ([`DEFAULT_ZOOM`]).
    pub(crate) const fn reset_zoom(&mut self) {
        self.zoom = DEFAULT_ZOOM;
    }

    /// Maps a viewport-local logical offset `(rel_x, rel_y)` into canvas coordinates.
    /// Returns `None` if any input or `self.zoom` is non-finite, `self.zoom <= 0.0`,
    /// or the scaled coordinate falls outside `i32` bounds.
    #[must_use]
    pub(crate) fn canvas_point_from_offset(&self, rel_x: f32, rel_y: f32) -> Option<Point> {
        if !rel_x.is_finite() || !rel_y.is_finite() || !self.zoom.is_finite() || self.zoom <= 0.0 {
            return None;
        }
        let x = finite_floor_to_i32(rel_x / self.zoom)?;
        let y = finite_floor_to_i32(rel_y / self.zoom)?;
        Some(Point::new(x, y))
    }

    /// Updates status-bar cursor coordinates (stores `Some(p)` only when in bounds).
    pub(crate) fn set_cursor_pos(&mut self, point: Option<Point>) {
        self.cursor_pos = point.filter(|p| self.canvas.in_bounds(p.x, p.y));
    }

    /// Resolves the active drawing color for a pointer button and current tool.
    const fn stroke_color(&self, button: PointerButton) -> Color {
        if matches!(self.tool, Tool::Eraser) {
            return self.secondary_color;
        }
        match button {
            PointerButton::Primary => self.primary_color,
            PointerButton::Secondary => self.secondary_color,
        }
    }

    /// Begins a pointer press / drag interaction at `point`.
    pub(crate) fn begin_stroke(&mut self, point: Point, button: PointerButton) {
        let color = self.stroke_color(button);
        match self.tool {
            Tool::Pencil | Tool::Eraser => {
                self.history.push(&self.canvas);
                self.canvas
                    .draw_brush_stamp(point, color, self.style.effective_size());
                self.drag = Some(DragState::Stroke {
                    last_point: point,
                    color,
                });
                self.texture_dirty = true;
            }
            Tool::Fill => {
                if self
                    .canvas
                    .get_pixel(point.x, point.y)
                    .is_some_and(|c| c != color)
                {
                    self.history.push(&self.canvas);
                    let _ = self.canvas.flood_fill(point, color);
                    self.texture_dirty = true;
                }
            }
            Tool::Eyedropper => {
                if let Some(picked) = self.canvas.pick_color(point) {
                    match button {
                        PointerButton::Primary => self.primary_color = picked,
                        PointerButton::Secondary => self.secondary_color = picked,
                    }
                    self.status_message =
                        format!("Picked RGB({}, {}, {})", picked.r, picked.g, picked.b);
                }
            }
            Tool::Line | Tool::Rect | Tool::Ellipse => {
                self.drag = Some(DragState::Shape {
                    tool: self.tool,
                    start: point,
                    current: point,
                    color,
                });
                self.texture_dirty = true;
            }
            Tool::Select => {
                self.begin_select_stroke(point, button);
            }
            Tool::Text => self.begin_text_entry(point, button),
        }
    }

    /// Starts a selection marquee or floating-move drag when `Tool::Select` is active.
    fn begin_select_stroke(&mut self, point: Point, button: PointerButton) {
        if button != PointerButton::Primary {
            return;
        }
        if self.selection_contains(point) {
            self.drag = Some(DragState::MoveSelection { last_point: point });
            return;
        }
        let had_selection = self.selection.is_some();
        self.commit_floating_selection();
        self.drag = Some(DragState::SelectMarquee {
            start: point,
            current: point,
            had_selection,
        });
        self.texture_dirty = true;
    }

    /// Returns `true` when `point` lies inside the active selection (or floating patch bounds).
    #[must_use]
    pub(crate) fn selection_contains(&self, point: Point) -> bool {
        let Some(active) = &self.selection else {
            return false;
        };
        active.floating.as_ref().map_or_else(
            || active.bounds.contains(point),
            |floating| {
                let px = i64::from(point.x);
                let py = i64::from(point.y);
                let x0 = i64::from(floating.offset.x);
                let y0 = i64::from(floating.offset.y);
                let x1 = x0 + i64::from(floating.patch.width());
                let y1 = y0 + i64::from(floating.patch.height());
                px >= x0 && px < x1 && py >= y0 && py < y1
            },
        )
    }

    /// Returns the selection outline rectangle `(x, y, width, height)` in canvas coordinates
    /// for rendering the dashed overlay during marquee drag or active selection.
    #[must_use]
    pub(crate) fn selection_outline_rect(&self) -> Option<(i64, i64, u32, u32)> {
        if let Some(DragState::SelectMarquee { start, current, .. }) = self.drag {
            let rect = SelectionRect::from_points_clamped(
                start,
                current,
                self.canvas.width(),
                self.canvas.height(),
            )?;
            return Some((
                i64::from(rect.x),
                i64::from(rect.y),
                rect.width,
                rect.height,
            ));
        }
        let active = self.selection.as_ref()?;
        Some(active.floating.as_ref().map_or_else(
            || {
                (
                    i64::from(active.bounds.x),
                    i64::from(active.bounds.y),
                    active.bounds.width,
                    active.bounds.height,
                )
            },
            |floating| {
                (
                    i64::from(floating.offset.x),
                    i64::from(floating.offset.y),
                    floating.patch.width(),
                    floating.patch.height(),
                )
            },
        ))
    }

    /// Lifts a stationary active selection into a [`FloatingSelection`] on first move or
    /// transform, cloning the pre-lift canvas and clearing the origin region with `secondary_color`.
    pub(crate) fn lift_selection_if_stationary(&mut self) {
        let Some(active) = &mut self.selection else {
            return;
        };
        if active.floating.is_some() {
            return;
        }
        let origin_snapshot = self.canvas.clone();
        let Some(patch) = self.canvas.copy_region(active.bounds) else {
            return;
        };
        let _ = self
            .canvas
            .clear_region(active.bounds, self.secondary_color);
        let Ok(ox) = i32::try_from(active.bounds.x) else {
            return;
        };
        let Ok(oy) = i32::try_from(active.bounds.y) else {
            return;
        };
        active.floating = Some(FloatingSelection {
            origin_snapshot: Some(origin_snapshot),
            patch,
            offset: Point::new(ox, oy),
        });
    }

    /// Recomputes clamped `active.bounds` from `floating.offset` and `floating.patch` size.
    pub(crate) fn update_floating_selection_bounds(&mut self) {
        let Some(active) = &mut self.selection else {
            return;
        };
        let Some(floating) = &active.floating else {
            return;
        };
        if let (Ok(pw), Ok(ph)) = (
            i32::try_from(floating.patch.width()),
            i32::try_from(floating.patch.height()),
        ) {
            let end = Point::new(
                floating.offset.x.saturating_add(pw - 1),
                floating.offset.y.saturating_add(ph - 1),
            );
            if let Some(clamped) = SelectionRect::from_points_clamped(
                floating.offset,
                end,
                self.canvas.width(),
                self.canvas.height(),
            ) {
                active.bounds = clamped;
            }
        }
    }

    /// Lifts pixels on first movement (clearing origin with `secondary_color`) and shifts
    /// the floating selection by `(dx, dy)`.
    fn move_active_selection_by(&mut self, dx: i32, dy: i32) {
        self.lift_selection_if_stationary();
        if let Some(floating) = self.selection.as_mut().and_then(|s| s.floating.as_mut()) {
            floating.offset = Point::new(
                floating.offset.x.saturating_add(dx),
                floating.offset.y.saturating_add(dy),
            );
            self.update_floating_selection_bounds();
            self.texture_dirty = true;
        }
    }

    /// Continues an active drag interaction to `point`.
    pub(crate) fn continue_stroke(&mut self, point: Point) {
        match &mut self.drag {
            Some(DragState::Stroke { last_point, color }) => {
                if *last_point != point {
                    self.canvas
                        .draw_line(*last_point, point, *color, self.style);
                    *last_point = point;
                    self.texture_dirty = true;
                }
            }
            Some(DragState::Shape { current, .. } | DragState::SelectMarquee { current, .. })
                if *current != point =>
            {
                *current = point;
                self.texture_dirty = true;
            }
            Some(DragState::MoveSelection { last_point }) => {
                let dx = point.x.saturating_sub(last_point.x);
                let dy = point.y.saturating_sub(last_point.y);
                if dx != 0 || dy != 0 {
                    *last_point = point;
                    self.move_active_selection_by(dx, dy);
                }
            }
            Some(DragState::Shape { .. } | DragState::SelectMarquee { .. }) | None => {}
        }
    }

    /// Completes the active drag interaction, committing any live shape preview or finalizing
    /// a selection marquee. Floating moves stay floating until deselected or confirmed.
    pub(crate) fn end_stroke(&mut self) {
        match self.drag.take() {
            Some(DragState::Shape {
                tool,
                start,
                current,
                color,
            }) => {
                let end = self.shape_end(tool, start, current);
                self.history.push(&self.canvas);
                match tool {
                    Tool::Line => self.canvas.draw_line(start, end, color, self.style),
                    Tool::Rect => self.canvas.draw_rect(start, end, color, self.style),
                    Tool::Ellipse => self.canvas.draw_ellipse(start, end, color, self.style),
                    Tool::Pencil
                    | Tool::Eraser
                    | Tool::Fill
                    | Tool::Eyedropper
                    | Tool::Select
                    | Tool::Text => {}
                }
                self.texture_dirty = true;
            }
            Some(DragState::SelectMarquee {
                start,
                current,
                had_selection,
            }) => {
                if had_selection && start == current {
                    self.selection = None;
                } else {
                    self.selection = SelectionRect::from_points_clamped(
                        start,
                        current,
                        self.canvas.width(),
                        self.canvas.height(),
                    )
                    .map(|bounds| ActiveSelection {
                        bounds,
                        floating: None,
                    });
                }
                self.texture_dirty = true;
            }
            Some(DragState::Stroke { .. } | DragState::MoveSelection { .. }) | None => {}
        }
    }

    /// Cancels an active drag interaction; discards live shape or marquee previews and any
    /// open text entry without mutating the canvas.
    pub(crate) fn cancel_stroke(&mut self) {
        let had_text = self.text_entry.take().is_some();
        if had_text
            || matches!(
                self.drag.take(),
                Some(DragState::Shape { .. } | DragState::SelectMarquee { .. })
            )
        {
            self.texture_dirty = true;
        }
    }

    /// Cancels an open text entry or any active drag, or cancels/restores an active
    /// selection on `Escape`.
    pub(crate) fn cancel_selection_or_drag(&mut self) {
        if self.text_entry.is_some() {
            self.cancel_text_entry();
            return;
        }
        if matches!(
            self.drag,
            Some(DragState::Shape { .. } | DragState::SelectMarquee { .. })
        ) {
            self.cancel_stroke();
            return;
        }
        self.drag = None;
        if let Some(active) = self.selection.take() {
            if let Some(floating) = active.floating
                && let Some(origin) = floating.origin_snapshot
            {
                self.canvas = origin;
            }
            self.texture_dirty = true;
            "Canceled selection".clone_into(&mut self.status_message);
        }
    }

    /// Commits any active floating selection onto the canvas as a single undoable step
    /// and clears `self.selection`.
    pub(crate) fn commit_floating_selection(&mut self) {
        self.drag = None;
        let Some(active) = self.selection.take() else {
            return;
        };
        let Some(floating) = active.floating else {
            self.texture_dirty = true;
            return;
        };
        let snapshot = floating
            .origin_snapshot
            .unwrap_or_else(|| self.canvas.clone());
        self.history.push(&snapshot);
        let _ = self.canvas.blit_region(floating.offset, &floating.patch);
        self.canvas.mark_dirty();
        self.texture_dirty = true;
        "Committed selection".clone_into(&mut self.status_message);
    }

    /// Copies the active selection (or floating patch) into the in-app clipboard.
    pub(crate) fn copy_selection(&mut self) {
        let Some(active) = &self.selection else {
            return;
        };
        let copied = match &active.floating {
            Some(floating) => Some(floating.patch.clone()),
            None => self.canvas.copy_region(active.bounds),
        };
        if let Some(patch) = copied {
            self.clipboard = Some(patch);
            "Copied selection".clone_into(&mut self.status_message);
        }
    }

    /// Deletes the active selection: fills stationary bounds with `secondary_color` (undoable),
    /// records pre-move history for lifted moves, or discards uncommitted pastes.
    pub(crate) fn delete_selection(&mut self) {
        self.drag = None;
        let Some(active) = self.selection.take() else {
            return;
        };
        if let Some(floating) = active.floating {
            if let Some(origin) = floating.origin_snapshot {
                self.history.push(&origin);
                self.canvas.mark_dirty();
            }
        } else {
            self.history.push(&self.canvas);
            let _ = self
                .canvas
                .clear_region(active.bounds, self.secondary_color);
        }
        self.texture_dirty = true;
        "Deleted selection".clone_into(&mut self.status_message);
    }

    /// Copies the active selection into the clipboard and deletes it from the canvas.
    pub(crate) fn cut_selection(&mut self) {
        if self.selection.is_none() {
            return;
        }
        self.copy_selection();
        self.delete_selection();
        "Cut selection".clone_into(&mut self.status_message);
    }

    /// Pastes the in-app clipboard as a floating selection at `(0, 0)` ready to position.
    pub(crate) fn paste_selection(&mut self) {
        let Some(patch) = self.clipboard.clone() else {
            return;
        };
        self.cancel_stroke();
        self.commit_floating_selection();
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
                origin_snapshot: None,
                patch,
                offset: Point::new(0, 0),
            }),
        });
        self.texture_dirty = true;
        "Pasted selection".clone_into(&mut self.status_message);
    }

    /// Crops the canvas to the active selection (committing floating pixels if present)
    /// as a single undoable edit.
    pub(crate) fn crop_to_selection(&mut self) {
        let Some(active) = self.selection.as_ref() else {
            return;
        };
        if let Some(floating) = &active.floating {
            let Ok(pw) = i32::try_from(floating.patch.width()) else {
                return;
            };
            let Ok(ph) = i32::try_from(floating.patch.height()) else {
                return;
            };
            let Some(clamped) = SelectionRect::from_points_clamped(
                floating.offset,
                Point::new(
                    floating.offset.x.saturating_add(pw - 1),
                    floating.offset.y.saturating_add(ph - 1),
                ),
                self.canvas.width(),
                self.canvas.height(),
            ) else {
                return;
            };
            let before = floating
                .origin_snapshot
                .clone()
                .unwrap_or_else(|| self.canvas.clone());
            let mut next = self.canvas.clone();
            let _ = next.blit_region(floating.offset, &floating.patch);
            if next.crop(clamped).is_ok() {
                let w = next.width();
                let h = next.height();
                self.history.push(&before);
                self.canvas = next;
                self.selection = None;
                self.drag = None;
                self.texture_dirty = true;
                self.status_message = format!("Cropped canvas to {w}x{h}");
            }
            return;
        }

        let bounds = active.bounds;
        let before = self.canvas.clone();
        if self.canvas.crop(bounds).is_ok() {
            self.history.push(&before);
            self.selection = None;
            self.drag = None;
            self.texture_dirty = true;
            self.status_message = format!(
                "Cropped canvas to {}x{}",
                self.canvas.width(),
                self.canvas.height()
            );
        }
    }

    /// Returns the RGBA8 bytes to display in the viewport (including live text, shape, or
    /// floating selection previews).
    #[must_use]
    pub(crate) fn display_rgba(&mut self) -> &[u8] {
        if let Some(entry) = &self.text_entry {
            self.canvas.copy_rgba_with_text_preview(
                &mut self.preview_buf,
                entry.origin,
                &entry.text,
                self.primary_color,
                self.font_size,
            );
            &self.preview_buf
        } else if let Some(DragState::Shape {
            tool,
            start,
            current,
            color,
        }) = self.drag
        {
            let end = self.shape_end(tool, start, current);
            self.canvas.copy_rgba_with_preview(
                &mut self.preview_buf,
                tool,
                start,
                end,
                color,
                self.style,
            );
            &self.preview_buf
        } else if let Some(floating) = self.selection.as_ref().and_then(|s| s.floating.as_ref()) {
            self.canvas.copy_rgba_with_selection_preview(
                &mut self.preview_buf,
                floating.offset,
                &floating.patch,
            );
            &self.preview_buf
        } else {
            self.canvas.as_rgba()
        }
    }

    /// Undoes the most recent edit, returning `true` if state changed.
    pub(crate) fn undo(&mut self) -> bool {
        self.cancel_stroke();
        if self
            .selection
            .as_ref()
            .is_some_and(|s| s.floating.is_some())
        {
            self.commit_floating_selection();
        } else {
            self.selection = None;
        }
        if self.history.undo(&mut self.canvas) {
            self.texture_dirty = true;
            "Undid last edit".clone_into(&mut self.status_message);
            true
        } else {
            false
        }
    }

    /// Redoes the most recently undone edit, returning `true` if state changed.
    pub(crate) fn redo(&mut self) -> bool {
        self.cancel_stroke();
        self.selection = None;
        if self.history.redo(&mut self.canvas) {
            self.texture_dirty = true;
            "Redid edit".clone_into(&mut self.status_message);
            true
        } else {
            false
        }
    }

    /// Clears the entire canvas with `secondary_color` (undoable).
    pub(crate) fn clear_canvas(&mut self) {
        self.cancel_stroke();
        if let Some(origin) = self
            .selection
            .take()
            .and_then(|s| s.floating)
            .and_then(|f| f.origin_snapshot)
        {
            self.canvas = origin;
        }
        self.history.push(&self.canvas);
        self.canvas.clear(self.secondary_color);
        self.texture_dirty = true;
        "Cleared canvas".clone_into(&mut self.status_message);
    }

    /// Opens the New Canvas modal initialized with current canvas dimensions.
    pub(crate) fn open_new_modal(&mut self) {
        self.pending_after_save = None;
        self.cancel_stroke();
        self.modal = ActiveModal::NewCanvas {
            width_text: self.canvas.width().to_string(),
            height_text: self.canvas.height().to_string(),
            error: None,
        };
    }

    /// Requests creating a new canvas, prompting first if unsaved changes exist.
    pub(crate) fn request_new_canvas(&mut self) {
        self.request_guarded_action(PendingAction::NewCanvas);
    }

    /// Validates and confirms the New Canvas modal, resetting canvas, history, and path.
    pub(crate) fn confirm_new_canvas(&mut self) {
        let ActiveModal::NewCanvas {
            width_text,
            height_text,
            error,
        } = &mut self.modal
        else {
            return;
        };

        let (w, h) = match parse_dimensions(width_text, height_text) {
            Ok(dims) => dims,
            Err(msg) => {
                *error = Some(msg);
                return;
            }
        };

        match Canvas::new(w, h, Color::WHITE) {
            Ok(new_canvas) => {
                self.canvas = new_canvas;
                self.history.clear();
                self.active_path = None;
                self.drag = None;
                self.selection = None;
                self.text_entry = None;
                self.texture_dirty = true;
                self.modal = ActiveModal::None;
                self.status_message = format!("Created {w}x{h} canvas");
            }
            Err(err) => {
                *error = Some(err.to_string());
            }
        }
    }

    /// Opens the Resize Canvas modal initialized with current canvas dimensions.
    pub(crate) fn open_resize_modal(&mut self) {
        self.pending_after_save = None;
        self.cancel_stroke();
        self.modal = ActiveModal::ResizeCanvas {
            width_text: self.canvas.width().to_string(),
            height_text: self.canvas.height().to_string(),
            error: None,
        };
    }

    /// Validates and confirms the Resize Canvas modal, pushing history only on actual resize.
    pub(crate) fn confirm_resize_canvas(&mut self) {
        let ActiveModal::ResizeCanvas {
            width_text,
            height_text,
            error,
        } = &mut self.modal
        else {
            return;
        };

        let (new_w, new_h) = match parse_dimensions(width_text, height_text) {
            Ok(dims) => dims,
            Err(msg) => {
                *error = Some(msg);
                return;
            }
        };

        if new_w == self.canvas.width() && new_h == self.canvas.height() {
            self.modal = ActiveModal::None;
            return;
        }

        let before = self.canvas.clone();
        match self.canvas.resize(new_w, new_h, self.secondary_color) {
            Ok(()) => {
                self.history.push(&before);
                self.drag = None;
                self.selection = None;
                self.text_entry = None;
                self.texture_dirty = true;
                self.modal = ActiveModal::None;
                self.status_message = format!("Resized canvas to {new_w}x{new_h}");
            }
            Err(err) => {
                *error = Some(err.to_string());
            }
        }
    }

    /// Opens the Open PNG modal prefilled with `active_path` (or empty string).
    pub(crate) fn open_load_modal(&mut self) {
        self.pending_after_save = None;
        self.cancel_stroke();
        let path_text = self
            .active_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        self.modal = ActiveModal::OpenPath {
            path_text,
            error: None,
        };
    }

    /// Requests opening a PNG file, prompting first if unsaved changes exist.
    pub(crate) fn request_open_path(&mut self) {
        self.request_guarded_action(PendingAction::OpenPath);
    }

    /// Requests quitting the application, prompting first if unsaved changes exist.
    pub(crate) fn request_quit(&mut self) {
        self.request_guarded_action(PendingAction::Quit);
    }

    fn request_guarded_action(&mut self, action: PendingAction) {
        self.cancel_stroke();
        self.pending_after_save = None;
        if self.canvas.is_dirty() {
            self.modal = ActiveModal::ConfirmUnsaved { action };
        } else {
            self.execute_pending_action(action);
        }
    }

    fn execute_pending_action(&mut self, action: PendingAction) {
        match action {
            PendingAction::NewCanvas => self.open_new_modal(),
            PendingAction::OpenPath => self.open_load_modal(),
            PendingAction::Quit => self.should_quit = true,
        }
    }

    /// Saves the document from the unsaved-changes confirmation modal and continues the
    /// pending action, routing untitled canvases through Save As first.
    pub(crate) fn confirm_unsaved_save(&mut self) {
        let ActiveModal::ConfirmUnsaved { action } = self.modal else {
            return;
        };
        if self.active_path.is_some() {
            self.save();
            if !self.canvas.is_dirty() {
                self.pending_after_save = None;
                self.modal = ActiveModal::None;
                self.execute_pending_action(action);
            }
        } else {
            self.open_save_as_with_pending(Some(action));
        }
    }

    /// Discards unsaved changes in the confirmation modal and executes the pending action.
    pub(crate) fn confirm_unsaved_discard(&mut self) {
        let ActiveModal::ConfirmUnsaved { action } = self.modal else {
            return;
        };
        self.pending_after_save = None;
        self.modal = ActiveModal::None;
        self.execute_pending_action(action);
    }

    /// Cancels the unsaved-changes confirmation modal without discarding edits.
    pub(crate) fn confirm_unsaved_cancel(&mut self) {
        if matches!(self.modal, ActiveModal::ConfirmUnsaved { .. }) {
            self.close_modal();
        }
    }

    /// Validates and confirms loading a PNG from the path in the Open modal.
    pub(crate) fn confirm_open_path(&mut self) {
        let ActiveModal::OpenPath { path_text, error } = &mut self.modal else {
            return;
        };

        let trimmed = path_text.trim().to_owned();
        if trimmed.is_empty() {
            *error = Some("Enter a file path".to_owned());
            return;
        }

        let started = std::time::Instant::now();
        let result = Canvas::load_png(&trimmed);
        telemetry::record(Event::Open, result.is_ok(), started.elapsed());
        match result {
            Ok(loaded) => {
                let w = loaded.width();
                let h = loaded.height();
                self.canvas = loaded;
                self.history.clear();
                self.active_path = Some(PathBuf::from(&trimmed));
                self.drag = None;
                self.selection = None;
                self.text_entry = None;
                self.texture_dirty = true;
                self.modal = ActiveModal::None;
                self.status_message = format!("Opened {trimmed} ({w}x{h})");
            }
            Err(err) => {
                let msg = err.to_string();
                *error = Some(msg.clone());
                self.status_message = msg;
            }
        }
    }

    /// Commits any open text entry, then saves to `active_path` if set, otherwise opens the
    /// Save As modal.
    pub(crate) fn save(&mut self) {
        let Some(path) = self.active_path.clone() else {
            self.open_save_as_modal();
            return;
        };

        self.confirm_text_entry();
        self.commit_floating_selection();
        let started = std::time::Instant::now();
        let result = self.canvas.save_png(&path);
        telemetry::record(Event::Save, result.is_ok(), started.elapsed());
        match result {
            Ok(()) => {
                self.canvas.mark_clean();
                self.status_message = format!("Saved {}", path.display());
            }
            Err(err) => {
                self.status_message = err.to_string();
            }
        }
    }

    /// Opens the Save As modal prefilled with `active_path` or `"untitled.png"`.
    pub(crate) fn open_save_as_modal(&mut self) {
        self.open_save_as_with_pending(None);
    }

    fn open_save_as_with_pending(&mut self, pending: Option<PendingAction>) {
        self.confirm_text_entry();
        self.cancel_stroke();
        self.pending_after_save = pending;
        let path_text = self
            .active_path
            .as_ref()
            .map_or_else(|| "untitled.png".to_owned(), |p| p.display().to_string());
        self.modal = ActiveModal::SaveAsPath {
            path_text,
            error: None,
        };
    }

    /// Validates and confirms saving a PNG to the path in the Save As modal.
    pub(crate) fn confirm_save_as_path(&mut self) {
        let trimmed = {
            let ActiveModal::SaveAsPath { path_text, error } = &mut self.modal else {
                return;
            };
            let trimmed = path_text.trim().to_owned();
            if trimmed.is_empty() {
                *error = Some("Enter a file path".to_owned());
                return;
            }
            trimmed
        };

        self.commit_floating_selection();
        let started = std::time::Instant::now();
        let result = self.canvas.save_png(&trimmed);
        telemetry::record(Event::Save, result.is_ok(), started.elapsed());
        match result {
            Ok(()) => {
                self.canvas.mark_clean();
                self.active_path = Some(PathBuf::from(&trimmed));
                self.modal = ActiveModal::None;
                self.status_message = format!("Saved {trimmed}");
                if let Some(action) = self.pending_after_save.take() {
                    self.execute_pending_action(action);
                }
            }
            Err(err) => {
                if let ActiveModal::SaveAsPath { error, .. } = &mut self.modal {
                    *error = Some(err.to_string());
                }
            }
        }
    }

    /// Closes any active modal without applying changes.
    pub(crate) fn close_modal(&mut self) {
        self.pending_after_save = None;
        self.modal = ActiveModal::None;
    }

    /// Dispatches a keyboard shortcut command.
    /// When a modal is open, only [`ShortcutCommand::CancelOrCloseModal`] is handled.
    pub(crate) fn handle_shortcut(&mut self, cmd: ShortcutCommand) {
        if self.modal != ActiveModal::None {
            if matches!(cmd, ShortcutCommand::CancelOrCloseModal) {
                self.close_modal();
            }
            return;
        }

        match cmd {
            ShortcutCommand::Undo => {
                let _ = self.undo();
            }
            ShortcutCommand::Redo => {
                let _ = self.redo();
            }
            ShortcutCommand::Save => self.save(),
            ShortcutCommand::SaveAs => self.open_save_as_modal(),
            ShortcutCommand::Open => self.request_open_path(),
            ShortcutCommand::New => self.request_new_canvas(),
            ShortcutCommand::SelectTool(tool) => self.set_tool(tool),
            ShortcutCommand::DecreaseBrushSize => self.decrement_brush_size(),
            ShortcutCommand::IncreaseBrushSize => self.increment_brush_size(),
            ShortcutCommand::ZoomIn => self.zoom_in(),
            ShortcutCommand::ZoomOut => self.zoom_out(),
            ShortcutCommand::ResetZoom => self.reset_zoom(),
            ShortcutCommand::Cut => self.cut_selection(),
            ShortcutCommand::Copy => self.copy_selection(),
            ShortcutCommand::Paste => self.paste_selection(),
            ShortcutCommand::DeleteSelection => self.delete_selection(),
            ShortcutCommand::ConfirmSelection => {
                self.confirm_text_entry();
                self.commit_floating_selection();
            }
            ShortcutCommand::CancelOrCloseModal => self.cancel_selection_or_drag(),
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
        format!(
            "{coords} · {}x{} · {} ({size_px} px) · {:.0}% · {path_label} · {state_label}",
            self.canvas.width(),
            self.canvas.height(),
            tool_label(self.tool),
            self.zoom * 100.0,
        )
    }

    /// Formats the native window title including document name and dirty marker.
    #[must_use]
    pub(crate) fn window_title(&self) -> String {
        let doc = self
            .active_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(
                || "Untitled".to_owned(),
                |name| name.to_string_lossy().into_owned(),
            );
        let dirty = if self.canvas.is_dirty() { "*" } else { "" };
        format!("{doc}{dirty} - Crust")
    }
}

mod constrain;
#[cfg(test)]
mod tests;
mod text;
mod transforms;
