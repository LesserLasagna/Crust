//! Pure-Rust application state, tool dispatch, modals, and shortcuts for Crust.

use std::path::PathBuf;

use crate::telemetry::{self, Event};
use crust_core::{Canvas, Color, History, Point, StrokeStyle, Tool};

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
    /// Close an open modal, or cancel an active shape drag.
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
    /// Active drag interaction, if any.
    pub(crate) drag: Option<DragState>,
    /// Whether the GPU canvas texture needs re-upload.
    pub(crate) texture_dirty: bool,
    /// Set to `true` when the user triggers Quit.
    pub(crate) should_quit: bool,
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
            drag: None,
            texture_dirty: true,
            should_quit: false,
            preview_buf: Vec::new(),
        }
    }

    /// Switches the active tool, cancelling any active shape preview or stroke drag.
    pub(crate) fn set_tool(&mut self, tool: Tool) {
        self.cancel_stroke();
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

    /// Sets the primary (foreground) color.
    pub(crate) const fn set_primary_color(&mut self, color: Color) {
        self.primary_color = color;
    }

    /// Sets the secondary (background / eraser) color.
    pub(crate) const fn set_secondary_color(&mut self, color: Color) {
        self.secondary_color = color;
    }

    /// Swaps primary and secondary colors.
    pub(crate) const fn swap_colors(&mut self) {
        std::mem::swap(&mut self.primary_color, &mut self.secondary_color);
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
            Some(DragState::Shape { current, .. }) if *current != point => {
                *current = point;
                self.texture_dirty = true;
            }
            Some(DragState::Shape { .. }) | None => {}
        }
    }

    /// Completes the active drag interaction, committing any live shape preview.
    pub(crate) fn end_stroke(&mut self) {
        if let Some(DragState::Shape {
            tool,
            start,
            current,
            color,
        }) = self.drag.take()
        {
            self.history.push(&self.canvas);
            match tool {
                Tool::Line => self.canvas.draw_line(start, current, color, self.style),
                Tool::Rect => self.canvas.draw_rect(start, current, color, self.style),
                Tool::Ellipse => self.canvas.draw_ellipse(start, current, color, self.style),
                Tool::Pencil | Tool::Eraser | Tool::Fill | Tool::Eyedropper => {}
            }
            self.texture_dirty = true;
        }
    }

    /// Cancels an active drag interaction; discards live shape previews without mutating canvas.
    pub(crate) const fn cancel_stroke(&mut self) {
        if matches!(self.drag.take(), Some(DragState::Shape { .. })) {
            self.texture_dirty = true;
        }
    }

    /// Returns the RGBA8 bytes to display in the viewport (including live shape preview if dragging).
    #[must_use]
    pub(crate) fn display_rgba(&mut self) -> &[u8] {
        if let Some(DragState::Shape {
            tool,
            start,
            current,
            color,
        }) = self.drag
        {
            self.canvas.copy_rgba_with_preview(
                &mut self.preview_buf,
                tool,
                start,
                current,
                color,
                self.style,
            );
            &self.preview_buf
        } else {
            self.canvas.as_rgba()
        }
    }

    /// Undoes the most recent edit, returning `true` if state changed.
    pub(crate) fn undo(&mut self) -> bool {
        self.cancel_stroke();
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
        self.history.push(&self.canvas);
        self.canvas.clear(self.secondary_color);
        self.texture_dirty = true;
        "Cleared canvas".clone_into(&mut self.status_message);
    }

    /// Opens the New Canvas modal initialized with current canvas dimensions.
    pub(crate) fn open_new_modal(&mut self) {
        self.cancel_stroke();
        self.modal = ActiveModal::NewCanvas {
            width_text: self.canvas.width().to_string(),
            height_text: self.canvas.height().to_string(),
            error: None,
        };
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

    /// Saves to `active_path` if set, otherwise opens the Save As modal.
    pub(crate) fn save(&mut self) {
        let Some(path) = self.active_path.clone() else {
            self.open_save_as_modal();
            return;
        };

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
        self.cancel_stroke();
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
        let ActiveModal::SaveAsPath { path_text, error } = &mut self.modal else {
            return;
        };

        let trimmed = path_text.trim().to_owned();
        if trimmed.is_empty() {
            *error = Some("Enter a file path".to_owned());
            return;
        }

        let started = std::time::Instant::now();
        let result = self.canvas.save_png(&trimmed);
        telemetry::record(Event::Save, result.is_ok(), started.elapsed());
        match result {
            Ok(()) => {
                self.canvas.mark_clean();
                self.active_path = Some(PathBuf::from(&trimmed));
                self.modal = ActiveModal::None;
                self.status_message = format!("Saved {trimmed}");
            }
            Err(err) => {
                *error = Some(err.to_string());
            }
        }
    }

    /// Closes any active modal without applying changes.
    pub(crate) fn close_modal(&mut self) {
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
            ShortcutCommand::Open => self.open_load_modal(),
            ShortcutCommand::New => self.open_new_modal(),
            ShortcutCommand::SelectTool(tool) => self.set_tool(tool),
            ShortcutCommand::DecreaseBrushSize => self.decrement_brush_size(),
            ShortcutCommand::IncreaseBrushSize => self.increment_brush_size(),
            ShortcutCommand::ZoomIn => self.zoom_in(),
            ShortcutCommand::ZoomOut => self.zoom_out(),
            ShortcutCommand::ResetZoom => self.reset_zoom(),
            ShortcutCommand::CancelOrCloseModal => self.cancel_stroke(),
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
        let dirty = if self.canvas.is_dirty() { "*" } else { "" };
        format!(
            "{coords} | {}x{} | {} ({} px) | {:.0}% | {path_label}{dirty}",
            self.canvas.width(),
            self.canvas.height(),
            tool_label(self.tool),
            self.style.effective_size(),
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crust_core::{Canvas, Color, Point, Tool};

    use super::{
        ActiveModal, DEFAULT_CANVAS_HEIGHT, DEFAULT_CANVAS_WIDTH, DEFAULT_ZOOM, MAX_BRUSH_SIZE,
        MAX_ZOOM, MIN_BRUSH_SIZE, MIN_ZOOM, PaintAppState, PointerButton, ShortcutCommand,
        ZOOM_PRESETS, tool_label,
    };

    fn small_state(w: u32, h: u32) -> PaintAppState {
        PaintAppState::with_canvas(Canvas::new(w, h, Color::WHITE).unwrap())
    }

    fn unique_temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "crust_wi004_{name}_{}_{nanos}.png",
            std::process::id()
        ))
    }

    #[test]
    fn defaults_and_initialization() {
        let state = PaintAppState::default();
        assert_eq!(state.canvas.width(), DEFAULT_CANVAS_WIDTH);
        assert_eq!(state.canvas.height(), DEFAULT_CANVAS_HEIGHT);
        assert!(!state.canvas.is_dirty());
        assert_eq!(state.tool, Tool::Pencil);
        assert_eq!(state.style.size, 1);
        assert!(!state.style.filled);
        assert_eq!(state.primary_color, Color::BLACK);
        assert_eq!(state.secondary_color, Color::WHITE);
        assert!((state.zoom - DEFAULT_ZOOM).abs() < f32::EPSILON);
        assert_eq!(state.modal, ActiveModal::None);
        assert!(state.texture_dirty);
        assert!(!state.should_quit);
    }

    #[test]
    fn tool_switching_brush_clamping_and_colors() {
        let mut state = small_state(16, 16);

        // Switching tool cancels active shape preview cleanly
        state.set_tool(Tool::Rect);
        state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
        state.continue_stroke(Point::new(8, 8));
        assert!(state.drag.is_some());
        state.set_tool(Tool::Pencil);
        assert!(state.drag.is_none());
        assert!(!state.canvas.is_dirty());

        // Brush clamping
        state.set_brush_size(0);
        assert_eq!(state.style.size, MIN_BRUSH_SIZE);
        state.decrement_brush_size();
        assert_eq!(state.style.size, MIN_BRUSH_SIZE);
        state.set_brush_size(999);
        assert_eq!(state.style.size, MAX_BRUSH_SIZE);
        state.increment_brush_size();
        assert_eq!(state.style.size, MAX_BRUSH_SIZE);
        state.decrement_brush_size();
        assert_eq!(state.style.size, MAX_BRUSH_SIZE - 1);
        state.increment_brush_size();
        assert_eq!(state.style.size, MAX_BRUSH_SIZE);

        // Fill & colors
        state.set_filled(true);
        assert!(state.style.filled);
        state.set_primary_color(Color::RED);
        state.set_secondary_color(Color::BLUE);
        state.swap_colors();
        assert_eq!(state.primary_color, Color::BLUE);
        assert_eq!(state.secondary_color, Color::RED);
    }

    #[test]
    fn zoom_clamping_and_coordinate_mapping() {
        let mut state = small_state(16, 16);

        // Zoom clamping & stepping
        state.set_zoom(f32::NAN);
        assert!((state.zoom - DEFAULT_ZOOM).abs() < f32::EPSILON);
        state.set_zoom(f32::INFINITY);
        assert!((state.zoom - DEFAULT_ZOOM).abs() < f32::EPSILON);
        state.set_zoom(0.01);
        assert!((state.zoom - MIN_ZOOM).abs() < f32::EPSILON);
        state.set_zoom(99.0);
        assert!((state.zoom - MAX_ZOOM).abs() < f32::EPSILON);

        state.reset_zoom();
        assert!((state.zoom - 1.0).abs() < f32::EPSILON);
        state.zoom_in();
        assert!((state.zoom - 2.0).abs() < f32::EPSILON);
        state.zoom_out();
        assert!((state.zoom - 1.0).abs() < f32::EPSILON);
        for _ in 0..ZOOM_PRESETS.len() {
            state.zoom_in();
        }
        assert!((state.zoom - MAX_ZOOM).abs() < f32::EPSILON);
        for _ in 0..ZOOM_PRESETS.len() {
            state.zoom_out();
        }
        assert!((state.zoom - MIN_ZOOM).abs() < f32::EPSILON);

        // Coordinate mapping
        state.set_zoom(2.0);
        assert_eq!(
            state.canvas_point_from_offset(5.9, 3.1),
            Some(Point::new(2, 1))
        );
        assert_eq!(
            state.canvas_point_from_offset(-1.0, 0.0),
            Some(Point::new(-1, 0))
        );
        assert_eq!(state.canvas_point_from_offset(f32::NAN, 0.0), None);
        assert_eq!(state.canvas_point_from_offset(0.0, f32::INFINITY), None);
        assert_eq!(state.canvas_point_from_offset(1e12, 0.0), None);

        state.set_cursor_pos(Some(Point::new(3, 4)));
        assert_eq!(state.cursor_pos, Some(Point::new(3, 4)));
        state.set_cursor_pos(Some(Point::new(16, 4)));
        assert_eq!(state.cursor_pos, None);
    }

    #[test]
    fn drawing_drags_fill_eyedropper_and_deferred_shape_previews() {
        let mut state = small_state(12, 12);

        // Pencil drag commits continuous line and pushes 1 undo snapshot
        state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
        state.continue_stroke(Point::new(4, 1));
        state.end_stroke();
        assert_eq!(state.history.undo_len(), 1);
        for x in 1..=4 {
            assert_eq!(state.canvas.get_pixel(x, 1), Some(Color::BLACK));
        }

        // Secondary button paints with secondary_color
        state.set_secondary_color(Color::RED);
        state.begin_stroke(Point::new(0, 0), PointerButton::Secondary);
        state.end_stroke();
        assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::RED));

        // Eraser paints with secondary_color even on primary button
        state.set_tool(Tool::Eraser);
        state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
        state.end_stroke();
        assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::RED));

        // Eyedropper samples primary & secondary without mutating canvas or history
        let hist_before = state.history.undo_len();
        state.set_tool(Tool::Eyedropper);
        state.begin_stroke(Point::new(2, 1), PointerButton::Primary);
        assert_eq!(state.primary_color, Color::BLACK);
        state.begin_stroke(Point::new(0, 0), PointerButton::Secondary);
        assert_eq!(state.secondary_color, Color::RED);
        assert_eq!(state.history.undo_len(), hist_before);

        // Fill: same-color & out-of-bounds are no-ops; different color pushes history
        state.set_tool(Tool::Fill);
        state.set_primary_color(Color::WHITE);
        state.begin_stroke(Point::new(10, 10), PointerButton::Primary);
        state.begin_stroke(Point::new(99, 99), PointerButton::Primary);
        assert_eq!(state.history.undo_len(), hist_before);

        state.set_primary_color(Color::GREEN);
        state.begin_stroke(Point::new(10, 10), PointerButton::Primary);
        assert_eq!(state.history.undo_len(), hist_before + 1);
        assert_eq!(state.canvas.get_pixel(10, 10), Some(Color::GREEN));

        // Shape previews (Line, Rect, Ellipse) do not mutate canvas until end_stroke
        state.canvas.mark_clean();
        for shape_tool in [Tool::Line, Tool::Rect, Tool::Ellipse] {
            state.set_tool(shape_tool);
            state.set_primary_color(Color::BLUE);
            state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
            state.continue_stroke(Point::new(8, 8));

            assert!(!state.canvas.is_dirty());
            let before_rgba = state.canvas.as_rgba().to_vec();
            let preview_rgba = state.display_rgba().to_vec();
            assert_ne!(preview_rgba, before_rgba);

            // Cancel discards preview without mutating canvas
            state.cancel_stroke();
            assert!(!state.canvas.is_dirty());
            assert_eq!(state.display_rgba(), before_rgba.as_slice());

            // Commit writes shape and pushes 1 undo snapshot
            let undo_before = state.history.undo_len();
            state.begin_stroke(Point::new(2, 2), PointerButton::Primary);
            state.continue_stroke(Point::new(8, 8));
            state.end_stroke();
            assert!(state.canvas.is_dirty());
            assert_eq!(state.history.undo_len(), undo_before + 1);
            state.canvas.mark_clean();
        }
    }

    #[test]
    fn undo_redo_clear_and_new_resize_modals() {
        let mut state = small_state(4, 4);
        state.set_secondary_color(Color::YELLOW);
        state.clear_canvas();
        assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::YELLOW));
        assert!(state.undo());
        assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::WHITE));
        assert!(state.redo());
        assert_eq!(state.canvas.get_pixel(0, 0), Some(Color::YELLOW));
        assert!(!state.redo());

        // NewCanvas invalid then valid
        state.open_new_modal();
        if let ActiveModal::NewCanvas {
            width_text,
            height_text,
            ..
        } = &mut state.modal
        {
            *width_text = "0".to_owned();
            *height_text = "abc".to_owned();
        }
        state.confirm_new_canvas();
        assert!(matches!(
            state.modal,
            ActiveModal::NewCanvas { error: Some(_), .. }
        ));

        if let ActiveModal::NewCanvas {
            width_text,
            height_text,
            ..
        } = &mut state.modal
        {
            *width_text = "6".to_owned();
            *height_text = "5".to_owned();
        }
        state.confirm_new_canvas();
        assert_eq!(state.modal, ActiveModal::None);
        assert_eq!(state.canvas.width(), 6);
        assert_eq!(state.canvas.height(), 5);
        assert!(!state.history.can_undo());
    }

    #[test]
    fn resize_modal_noop_invalid_and_undoable() {
        let mut state = small_state(6, 5);

        // ResizeCanvas: same-size no-op, invalid error, valid undoable resize
        state.open_resize_modal();
        state.confirm_resize_canvas();
        assert_eq!(state.modal, ActiveModal::None);
        assert!(!state.history.can_undo());

        state.open_resize_modal();
        if let ActiveModal::ResizeCanvas { width_text, .. } = &mut state.modal {
            *width_text = "0".to_owned();
        }
        state.confirm_resize_canvas();
        assert!(matches!(
            state.modal,
            ActiveModal::ResizeCanvas { error: Some(_), .. }
        ));
        assert!(!state.history.can_undo());

        if let ActiveModal::ResizeCanvas {
            width_text,
            height_text,
            ..
        } = &mut state.modal
        {
            *width_text = "8".to_owned();
            *height_text = "7".to_owned();
        }
        state.confirm_resize_canvas();
        assert_eq!(state.modal, ActiveModal::None);
        assert_eq!(state.canvas.width(), 8);
        assert_eq!(state.canvas.height(), 7);
        assert!(state.undo());
        assert_eq!(state.canvas.width(), 6);
    }

    #[test]
    fn save_as_save_and_open_png_modal_flows() {
        let mut state = small_state(6, 5);

        // Save when active_path is None opens SaveAsPath modal
        state.save();
        assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));
        if let ActiveModal::SaveAsPath { path_text, .. } = &mut state.modal {
            *path_text = "   ".to_owned();
        }
        state.confirm_save_as_path();
        assert!(matches!(
            state.modal,
            ActiveModal::SaveAsPath { error: Some(_), .. }
        ));

        let path = unique_temp_path("flow");
        if let ActiveModal::SaveAsPath { path_text, .. } = &mut state.modal {
            *path_text = path.display().to_string();
        }
        state.confirm_save_as_path();
        assert_eq!(state.modal, ActiveModal::None);
        assert_eq!(state.active_path.as_ref(), Some(&path));
        assert!(!state.canvas.is_dirty());

        // Edit marks dirty (*), direct save clears dirty
        state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
        state.end_stroke();
        assert!(state.canvas.is_dirty());
        assert!(state.status_bar_summary().contains('*'));
        assert!(state.window_title().contains('*'));
        state.save();
        assert!(!state.canvas.is_dirty());

        // OpenPath modal error cases & valid load
        state.open_load_modal();
        if let ActiveModal::OpenPath { path_text, .. } = &mut state.modal {
            *path_text = String::new();
        }
        state.confirm_open_path();
        assert!(matches!(
            state.modal,
            ActiveModal::OpenPath { error: Some(_), .. }
        ));

        let missing = unique_temp_path("missing");
        if let ActiveModal::OpenPath { path_text, .. } = &mut state.modal {
            *path_text = missing.display().to_string();
        }
        state.confirm_open_path();
        assert!(matches!(
            state.modal,
            ActiveModal::OpenPath { error: Some(_), .. }
        ));

        if let ActiveModal::OpenPath { path_text, .. } = &mut state.modal {
            *path_text = path.display().to_string();
        }
        state.confirm_open_path();
        assert_eq!(state.modal, ActiveModal::None);
        assert_eq!(state.canvas.get_pixel(1, 1), Some(Color::BLACK));
        assert!(!state.history.can_undo());

        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn status_bar_and_tool_labels() {
        let mut state = small_state(10, 20);
        state.set_cursor_pos(Some(Point::new(3, 7)));
        let summary = state.status_bar_summary();
        assert!(summary.contains("(3, 7)"));
        assert!(summary.contains("10x20"));
        assert!(summary.contains("Pencil"));
        assert!(summary.contains("100%"));
        assert!(summary.contains("Untitled"));
        assert!(!summary.contains('*'));
        assert_eq!(state.window_title(), "Untitled - Crust");

        state.set_cursor_pos(None);
        assert!(state.status_bar_summary().contains("(-, -)"));

        for (tool, expected) in [
            (Tool::Pencil, "Pencil"),
            (Tool::Eraser, "Eraser"),
            (Tool::Fill, "Fill"),
            (Tool::Line, "Line"),
            (Tool::Rect, "Rect"),
            (Tool::Ellipse, "Ellipse"),
            (Tool::Eyedropper, "Eyedropper"),
        ] {
            assert_eq!(tool_label(tool), expected);
            state.handle_shortcut(ShortcutCommand::SelectTool(tool));
            assert_eq!(state.tool, tool);
        }
    }

    #[test]
    fn shortcuts_and_modal_suppression() {
        let mut state = small_state(10, 20);
        state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Eyedropper));

        state.handle_shortcut(ShortcutCommand::IncreaseBrushSize);
        assert_eq!(state.style.size, 2);
        state.handle_shortcut(ShortcutCommand::DecreaseBrushSize);
        assert_eq!(state.style.size, 1);

        state.handle_shortcut(ShortcutCommand::ZoomIn);
        assert!((state.zoom - 2.0).abs() < f32::EPSILON);
        state.handle_shortcut(ShortcutCommand::ZoomOut);
        assert!((state.zoom - 1.0).abs() < f32::EPSILON);
        state.handle_shortcut(ShortcutCommand::ZoomIn);
        state.handle_shortcut(ShortcutCommand::ResetZoom);
        assert!((state.zoom - 1.0).abs() < f32::EPSILON);

        state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Pencil));
        state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
        state.end_stroke();
        state.handle_shortcut(ShortcutCommand::Undo);
        assert!(!state.canvas.is_dirty());
        state.handle_shortcut(ShortcutCommand::Redo);
        assert!(state.canvas.is_dirty());

        // Modal open suppresses tool/zoom/edit shortcuts, except CancelOrCloseModal
        state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Eyedropper));
        state.handle_shortcut(ShortcutCommand::New);
        assert!(matches!(state.modal, ActiveModal::NewCanvas { .. }));
        state.handle_shortcut(ShortcutCommand::SelectTool(Tool::Pencil));
        assert_eq!(state.tool, Tool::Eyedropper);
        state.handle_shortcut(ShortcutCommand::ZoomIn);
        assert!((state.zoom - 1.0).abs() < f32::EPSILON);
        state.handle_shortcut(ShortcutCommand::CancelOrCloseModal);
        assert_eq!(state.modal, ActiveModal::None);

        state.handle_shortcut(ShortcutCommand::Open);
        assert!(matches!(state.modal, ActiveModal::OpenPath { .. }));
        state.close_modal();
        state.handle_shortcut(ShortcutCommand::SaveAs);
        assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));
        state.close_modal();
        state.handle_shortcut(ShortcutCommand::Save);
        assert!(matches!(state.modal, ActiveModal::SaveAsPath { .. }));
    }
}
