//! Pure-Rust application state, tool dispatch, modals, and shortcuts for Crust.

use std::collections::VecDeque;
use std::path::PathBuf;

use crate::clipboard::{ImageClipboard, NoopClipboard};
use crate::preferences::UserPreferences;
use crate::telemetry::{self, Event};
use crate::updates::UpdateCheckState;
use crust_core::{
    Canvas, Color, DEFAULT_FONT_SIZE, History, Point, ResizeMode, SelectionBuffer, SelectionRect,
    StrokeStyle, Tool,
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
        /// History label still to record: the pre-stroke snapshot is taken when
        /// the stroke first reaches the canvas, so one that stays outside it
        /// leaves history untouched.
        pending_label: Option<&'static str>,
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
    /// Drag repositioning the live text entry preview before commit.
    MoveText {
        /// Previous pointer coordinate in canvas space.
        last_point: Point,
        /// Whether the pointer moved after press (distinguishes drag from click).
        moved: bool,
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
    /// History timeline label recorded when the patch is committed.
    pub(crate) action: &'static str,
    /// Whether preview and commit use Porter-Duff `source-over` alpha compositing.
    pub(crate) composite_alpha: bool,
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
    /// Open a PNG file via the path prompt (desktop) or browser file picker (`wasm32`).
    OpenPath,
    /// Open a drag-and-dropped PNG image buffer.
    OpenDropped,
    /// Close the application window.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "window quit is desktop-only")
    )]
    Quit,
}

#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) use commands::{
    CANCEL_CHORD, COMMANDS, CONFIRM_CHORD, CommandEntry, DECREASE_BRUSH_CHORD, EXTRA_SHORTCUTS,
    INCREASE_BRUSH_CHORD, OmniCommand, chord_command, global_chord_command, menu_parts,
    omni_bar_menu_parts, tool_hotkey, tool_order,
};
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) use formatting::dirty_status_word;
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) use omni_bar::{OmniBarDraft, omni_matches};
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) use persistence::WebFileIntent;
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) use resize::{CanvasResizeDrag, ResizeHandle};
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) use settings::{PreferencesStorage, SettingsDraft, SettingsSection};
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) use web_clipboard::WebClipboardIntent;

/// Currently open modal dialog.
#[derive(Debug, Clone, PartialEq)]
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
        /// Resize algorithm (`Crop / Extend` or nearest-neighbor `Stretch`).
        mode: ResizeMode,
        /// Whether editing one dimension keeps the paired dimension proportional.
        lock_aspect: bool,
        /// Locked width-to-height ratio captured when opening the modal or toggling lock on.
        aspect_ratio: f64,
        /// Validation error shown inside the dialog, if any.
        error: Option<String>,
    },
    /// Open PNG file path prompt.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "local path open prompt is desktop-only")
    )]
    OpenPath {
        /// File path input text.
        path_text: String,
        /// Validation or I/O error shown inside the dialog, if any.
        error: Option<String>,
    },
    /// Import / Place Image PNG file path prompt.
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "local path place prompt is desktop-only")
    )]
    PlaceImagePath {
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
    /// Application version, license, and documentation links dialog.
    About,
    /// Explicit on-demand GitHub release update check dialog.
    CheckUpdates,
    /// Application settings and persistent user preferences dialog (`Ctrl+,`).
    Settings(SettingsDraft),
    /// Omni Bar command palette overlay (`Ctrl+K` / `Ctrl+Shift+P`).
    OmniBar(OmniBarDraft),
}

impl ActiveModal {
    /// Returns `true` for auxiliary overlays unrelated to in-flight document saves/prompts.
    pub(crate) const fn is_non_document(&self) -> bool {
        matches!(
            self,
            Self::Settings(_) | Self::About | Self::CheckUpdates | Self::OmniBar(_)
        )
    }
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
    /// Toggle the pixel grid overlay shown at `>= 400%` zoom.
    TogglePixelGrid,
    /// Open the application Settings modal (`Ctrl+,`).
    OpenSettings,
    /// Open the Omni Bar command palette (`Ctrl+K` / `Ctrl+Shift+P`).
    OpenOmniBar,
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

/// Returns whether a circular brush stroke from `from` to `to` with `style`
/// paints at least one pixel on `canvas`.
#[must_use]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn stroke_reaches_canvas(
    canvas: &Canvas,
    style: StrokeStyle,
    from: Point,
    to: Point,
) -> bool {
    canvas.stroke_reaches_canvas(from, to, style)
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

/// Whether the in-app clipboard matches the OS clipboard or diverged on a failed write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum ClipboardSync {
    Synced,
    LocalOnly,
}

/// Complete testable state for the Crust paint application.
#[derive(Debug)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "texture refresh, quit, Shift constraint, and pixel grid are independent flags, not one state machine"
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
    /// Latest status of any explicit `Help -> Check for Updates...` request.
    pub(crate) update_check: UpdateCheckState,
    /// Deferred action waiting for an untitled `Save As` completion.
    pub(crate) pending_after_save: Option<PendingAction>,
    /// Deferred drag-and-dropped PNG `(name, bytes)` awaiting confirmation.
    pub(crate) pending_dropped_file: Option<(String, Vec<u8>)>,
    /// Next browser file I/O intent awaiting execution by the `wasm32` bridge.
    pub(crate) pending_web_intent: Option<WebFileIntent>,
    /// FIFO queue of browser clipboard intents awaiting execution by the `wasm32` bridge.
    pub(crate) pending_web_clipboard_intents: VecDeque<WebClipboardIntent>,
    /// Monotonic document generation incremented whenever the active canvas is replaced.
    pub(crate) document_generation: u64,
    /// Monotonic sequence counter for browser placement requests on the current document.
    pub(crate) active_place_seq: u64,
    /// Monotonic sequence counter for browser save requests.
    pub(crate) active_save_seq: u64,
    /// Monotonic sequence number for browser clipboard paste requests/events.
    pub(crate) clipboard_paste_seq: u64,
    /// Monotonic sequence number for browser clipboard copy/cut writes.
    pub(crate) clipboard_copy_seq: u64,
    /// Active drag interaction, if any.
    pub(crate) drag: Option<DragState>,
    /// Active interactive canvas edge/corner resize drag preview, if any.
    pub(crate) resize_drag: Option<CanvasResizeDrag>,
    /// Active interactive selection edge/corner resize drag preview, if any.
    pub(crate) selection_resize_drag: Option<selection_resize::SelectionResizeDrag>,
    /// Active rectangular selection (and optional floating payload), if any.
    pub(crate) selection: Option<ActiveSelection>,
    /// In-app RGBA8 clipboard buffer populated by `Copy` / `Cut`.
    pub(crate) clipboard: Option<SelectionBuffer>,
    /// Tracks whether the latest in-app `Copy`/`Cut` failed to sync to the OS clipboard.
    pub(crate) clipboard_sync: ClipboardSync,
    /// OS system clipboard backend (no-op in headless tests).
    system_clipboard: Box<dyn ImageClipboard>,
    /// Active GPU max texture side reported by `egui` (used to reject unsupported pastes).
    max_texture_side: Option<u32>,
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
    /// Whether the pixel grid overlay is enabled (drawn only at `>= pixel_grid_min_zoom` zoom).
    pub(crate) show_pixel_grid: bool,
    /// Whether the miniature history timeline strip is shown.
    pub(crate) show_history_timeline: bool,
    /// Canvas region changed by the latest undo, redo, or timeline jump.
    pub(crate) history_flash: Option<timeline::HistoryFlash>,
    /// Active persistent user preferences.
    pub(crate) preferences: UserPreferences,
    /// Persistence backend for saving settings changes.
    pub(crate) preferences_storage: PreferencesStorage,
    /// Whether a telemetry opt-out is applied in memory but failed to persist.
    pub(crate) telemetry_opt_out_unsaved: bool,
    /// Whether the current canvas is the untouched preference-created startup
    /// canvas still awaiting its one-time renderer texture-limit check.
    pub(crate) startup_canvas_pending_limit_check: bool,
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
            update_check: UpdateCheckState::Idle,
            pending_after_save: None,
            pending_dropped_file: None,
            pending_web_intent: None,
            pending_web_clipboard_intents: VecDeque::new(),
            document_generation: 0,
            active_place_seq: 0,
            active_save_seq: 0,
            clipboard_paste_seq: 0,
            clipboard_copy_seq: 0,
            drag: None,
            resize_drag: None,
            selection_resize_drag: None,
            selection: None,
            clipboard: None,
            clipboard_sync: ClipboardSync::Synced,
            system_clipboard: Box::new(NoopClipboard),
            max_texture_side: None,
            texture_dirty: true,
            should_quit: false,
            constrain_shapes: false,
            text_entry: None,
            next_text_entry_id: 1,
            font_size: DEFAULT_FONT_SIZE,
            show_pixel_grid: false,
            show_history_timeline: true,
            history_flash: None,
            preferences: UserPreferences::default(),
            preferences_storage: PreferencesStorage::MemoryOnly,
            telemetry_opt_out_unsaved: false,
            startup_canvas_pending_limit_check: false,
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
        self.primary_color = color;
        if let Some(entry) = &mut self.text_entry {
            let entry_changed = entry.color.r != color.r
                || entry.color.g != color.g
                || entry.color.b != color.b
                || entry.color.a != color.a;
            if entry_changed {
                entry.color = color;
                self.texture_dirty = true;
            }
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
        if changed && let Some(entry) = &mut self.text_entry {
            entry.color = self.primary_color;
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
                let label = tool_label(self.tool);
                let reaches = stroke_reaches_canvas(&self.canvas, self.style, point, point);
                if reaches {
                    self.history.push_labeled(&self.canvas, label);
                }
                self.canvas
                    .draw_brush_stamp(point, color, self.style.effective_size());
                self.drag = Some(DragState::Stroke {
                    last_point: point,
                    color,
                    pending_label: (!reaches).then_some(label),
                });
                self.texture_dirty = true;
            }
            Tool::Fill => {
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
            Tool::Text => {
                if button == PointerButton::Primary
                    && self.text_entry.is_some()
                    && self.text_entry_contains(point)
                {
                    self.drag = Some(DragState::MoveText {
                        last_point: point,
                        moved: false,
                    });
                } else {
                    self.begin_text_entry(point, button);
                }
            }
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
        if let Some(drag) = &self.selection_resize_drag {
            return Some((
                i64::from(drag.preview_offset.x),
                i64::from(drag.preview_offset.y),
                drag.preview_width,
                drag.preview_height,
            ));
        }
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
            action: "Move Selection",
            composite_alpha: false,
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
    pub(crate) fn move_active_selection_by(&mut self, dx: i32, dy: i32) {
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
            Some(DragState::Stroke {
                last_point,
                color,
                pending_label,
            }) => {
                if *last_point != point {
                    let from = std::mem::replace(last_point, point);
                    if stroke_reaches_canvas(&self.canvas, self.style, from, point)
                        && let Some(label) = pending_label.take()
                    {
                        self.history.push_labeled(&self.canvas, label);
                    }
                    self.canvas.draw_line(from, point, *color, self.style);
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
            Some(DragState::MoveText { last_point, moved }) => {
                let dx = point.x.saturating_sub(last_point.x);
                let dy = point.y.saturating_sub(last_point.y);
                if (dx != 0 || dy != 0)
                    && let Some(entry) = &mut self.text_entry
                {
                    *last_point = point;
                    *moved = true;
                    entry.origin = Point::new(
                        entry.origin.x.saturating_add(dx),
                        entry.origin.y.saturating_add(dy),
                    );
                    self.texture_dirty = true;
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
                self.history.push_labeled(&self.canvas, tool_label(tool));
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
            Some(DragState::MoveText {
                last_point,
                moved: false,
            }) => {
                self.begin_text_entry(last_point, PointerButton::Primary);
            }
            Some(
                DragState::Stroke { .. }
                | DragState::MoveSelection { .. }
                | DragState::MoveText { moved: true, .. },
            )
            | None => {}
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

    /// Cancels any active canvas-resize or pointer drag (discarding live shape and
    /// marquee previews) before an overlay opens, leaving open text drafts and
    /// floating selections untouched.
    pub(crate) fn cancel_drag_previews(&mut self) {
        self.cancel_canvas_resize();
        if self.selection_resize_drag.take().is_some() {
            self.texture_dirty = true;
        }
        if matches!(
            self.drag.take(),
            Some(DragState::Shape { .. } | DragState::SelectMarquee { .. })
        ) {
            self.texture_dirty = true;
        }
    }

    /// Cancels an active resize drag, an open text entry, any active drag, or
    /// cancels/restores an active selection on `Escape`.
    pub(crate) fn cancel_selection_or_drag(&mut self) {
        if self.resize_drag.is_some() {
            self.cancel_canvas_resize();
            return;
        }
        if self.selection_resize_drag.take().is_some() {
            self.texture_dirty = true;
            "Canceled selection resize".clone_into(&mut self.status_message);
            return;
        }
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
        self.selection_resize_drag = None;
        let Some(active) = self.selection.take() else {
            return;
        };
        let Some(floating) = active.floating else {
            self.texture_dirty = true;
            return;
        };
        let label = floating.action;
        let snapshot = floating
            .origin_snapshot
            .unwrap_or_else(|| self.canvas.clone());
        self.history.push_labeled(&snapshot, label);
        let _ = if floating.composite_alpha {
            self.canvas
                .composite_region(floating.offset, &floating.patch)
        } else {
            self.canvas.blit_region(floating.offset, &floating.patch)
        };
        self.canvas.mark_dirty();
        self.texture_dirty = true;
        "Committed selection".clone_into(&mut self.status_message);
    }

    /// Deletes the active selection: fills stationary bounds with `secondary_color` (undoable),
    /// records pre-move history for lifted moves, or discards uncommitted pastes.
    pub(crate) fn delete_selection(&mut self) {
        self.remove_selection("Delete Selection");
    }

    /// Removes the active selection like [`Self::delete_selection`], recording `label`
    /// as the history timeline action.
    pub(crate) fn remove_selection(&mut self, label: &'static str) {
        self.drag = None;
        let Some(active) = self.selection.take() else {
            return;
        };
        if let Some(floating) = active.floating {
            if let Some(origin) = floating.origin_snapshot {
                self.history.push_labeled(&origin, label);
                self.canvas.mark_dirty();
            }
        } else {
            self.history.push_labeled(&self.canvas, label);
            let _ = self
                .canvas
                .clear_region(active.bounds, self.secondary_color);
        }
        self.texture_dirty = true;
        "Deleted selection".clone_into(&mut self.status_message);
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
            let _ = if floating.composite_alpha {
                next.composite_region(floating.offset, &floating.patch)
            } else {
                next.blit_region(floating.offset, &floating.patch)
            };
            if next.crop(clamped).is_ok() {
                let w = next.width();
                let h = next.height();
                self.history.push_labeled(&before, "Crop");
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
            self.history.push_labeled(&before, "Crop");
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
            let style = self.text_entry_style(entry);
            self.canvas.copy_rgba_with_text_preview_styled(
                &mut self.preview_buf,
                entry.origin,
                &entry.text,
                style,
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
            let (offset, patch) = self
                .selection_resize_drag
                .as_ref()
                .map_or((floating.offset, &floating.patch), |drag| {
                    (drag.preview_offset, &drag.preview_patch)
                });
            if floating.composite_alpha {
                self.canvas
                    .copy_rgba_with_composite_preview(&mut self.preview_buf, offset, patch);
            } else {
                self.canvas
                    .copy_rgba_with_selection_preview(&mut self.preview_buf, offset, patch);
            }
            &self.preview_buf
        } else {
            self.canvas.as_rgba()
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
        self.history.push_labeled(&self.canvas, "Clear Canvas");
        self.canvas.clear(self.secondary_color);
        self.texture_dirty = true;
        "Cleared canvas".clone_into(&mut self.status_message);
    }

    /// Opens the New Canvas modal initialized with configured default dimensions.
    pub(crate) fn open_new_modal(&mut self) {
        self.pending_after_save = None;
        self.pending_dropped_file = None;
        self.cancel_stroke();
        self.modal = ActiveModal::NewCanvas {
            width_text: self.preferences.default_canvas_width.to_string(),
            height_text: self.preferences.default_canvas_height.to_string(),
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

        match Canvas::new(w, h, self.preferences.default_background_color) {
            Ok(new_canvas) => {
                self.canvas = new_canvas;
                self.document_generation = self.document_generation.wrapping_add(1);
                self.history.clear();
                self.active_path = None;
                self.drag = None;
                self.selection = None;
                self.text_entry = None;
                self.texture_dirty = true;
                self.modal = ActiveModal::None;
                self.pending_web_intent = Some(WebFileIntent::ClearRetainedHandle);
                self.status_message = format!("Created {w}x{h} canvas");
            }
            Err(err) => {
                *error = Some(err.to_string());
            }
        }
    }

    /// Closes any active modal without applying changes.
    /// Auxiliary non-document overlays keep deferred document continuations intact.
    pub(crate) fn close_modal(&mut self) {
        if !self.modal.is_non_document() {
            self.pending_after_save = None;
            self.pending_dropped_file = None;
        }
        self.modal = ActiveModal::None;
    }

    /// Opens the `Help -> About Crust` modal dialog when no document modal is active.
    pub(crate) fn open_about_modal(&mut self) {
        if self.modal != ActiveModal::None
            && !matches!(self.modal, ActiveModal::About | ActiveModal::CheckUpdates)
        {
            return;
        }
        self.drag = None;
        self.modal = ActiveModal::About;
    }

    /// Opens the `Help -> Check for Updates...` modal dialog when no document modal is active.
    pub(crate) fn open_check_updates_modal(&mut self) {
        if self.modal != ActiveModal::None
            && !matches!(self.modal, ActiveModal::About | ActiveModal::CheckUpdates)
        {
            return;
        }
        self.drag = None;
        #[cfg(target_arch = "wasm32")]
        {
            self.update_check = UpdateCheckState::WebManaged;
        }
        self.modal = ActiveModal::CheckUpdates;
    }

    /// Dispatches a keyboard shortcut command.
    /// When a modal is open, only [`ShortcutCommand::CancelOrCloseModal`] is handled.
    pub(crate) fn handle_shortcut(&mut self, cmd: ShortcutCommand) {
        if self.modal != ActiveModal::None {
            if matches!(cmd, ShortcutCommand::CancelOrCloseModal) {
                if matches!(self.modal, ActiveModal::OmniBar(_)) {
                    self.close_omni_bar();
                } else {
                    self.close_modal();
                }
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
            #[cfg(not(target_arch = "wasm32"))]
            ShortcutCommand::Save => self.save(),
            #[cfg(not(target_arch = "wasm32"))]
            ShortcutCommand::SaveAs => self.open_save_as_modal(),
            #[cfg(target_arch = "wasm32")]
            ShortcutCommand::Save => self.queue_web_save(false, false),
            #[cfg(target_arch = "wasm32")]
            ShortcutCommand::SaveAs => self.queue_web_save_as(false),
            ShortcutCommand::Open => self.request_open_path(),
            ShortcutCommand::New => self.request_new_canvas(),
            ShortcutCommand::SelectTool(tool) => self.set_tool(tool),
            ShortcutCommand::DecreaseBrushSize => self.decrement_brush_size(),
            ShortcutCommand::IncreaseBrushSize => self.increment_brush_size(),
            ShortcutCommand::ZoomIn => self.zoom_in(),
            ShortcutCommand::ZoomOut => self.zoom_out(),
            ShortcutCommand::ResetZoom => self.reset_zoom(),
            ShortcutCommand::TogglePixelGrid => self.toggle_pixel_grid(),
            ShortcutCommand::OpenSettings => self.open_settings_modal(),
            ShortcutCommand::OpenOmniBar => self.open_omni_bar(),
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
}

mod clipboard;
mod commands;
mod constrain;
mod formatting;
mod omni_bar;
mod persistence;
mod pixel_grid;
mod resize;
mod selection_resize;
mod settings;
#[cfg(test)]
mod tests;
mod text;
mod timeline;
mod transforms;
mod web_clipboard;

#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) use selection_resize::SelectionResizeHandle;
