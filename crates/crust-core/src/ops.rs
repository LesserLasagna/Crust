//! Shared whole-operation drawing and placement recipes used by all Crust surfaces.

use crate::canvas::{Canvas, CanvasError, Point, ResizeMode};
use crate::catalog::OperationId;
use crate::color::Color;
use crate::selection::{PlacementGeometry, SelectionBuffer, compute_placement_geometry};
use crate::text::TextAlign;
use crate::tools::{BrushTip, StrokeStyle, Tool};
use crate::transforms::ImageTransform;

/// Smallest supported brush or shape outline diameter in pixels.
pub const MIN_BRUSH_SIZE: u32 = 1;
/// Largest supported brush or shape outline diameter in pixels.
pub const MAX_BRUSH_SIZE: u32 = 64;
/// Maximum number of points allowed in a single stroke operation.
pub const MAX_STROKE_POINTS: usize = 10_000;
/// Smallest supported undo/redo step count per request.
pub const MIN_HISTORY_STEPS: u32 = 1;
/// Largest supported undo/redo step count per request.
pub const MAX_HISTORY_STEPS: u32 = 100;
/// Minimum supported viewport zoom factor.
pub const MIN_ZOOM: f32 = 0.25;
/// Maximum supported viewport zoom factor.
pub const MAX_ZOOM: f32 = 16.0;

/// Color palette slot targeted by eyedropper sampling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorSlot {
    /// Primary/foreground color slot.
    #[default]
    Primary,
    /// Secondary/background color slot.
    Secondary,
}

impl ColorSlot {
    /// All supported color slots in canonical wire order.
    pub const ALL: [Self; 2] = [Self::Primary, Self::Secondary];

    /// Returns the lowercase wire name (`"primary"` or `"secondary"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Secondary => "secondary",
        }
    }

    /// Parses a lowercase wire name into a [`ColorSlot`].
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.as_str() == raw)
    }
}

/// Target surface for geometric or pixel transformations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TransformTarget {
    /// Transform active selection if present, otherwise the whole canvas.
    #[default]
    Auto,
    /// Require and transform the active selection.
    Selection,
    /// Transform the whole canvas (committing or dropping selection as defined by the surface).
    Canvas,
}

impl TransformTarget {
    /// All supported transform targets in canonical wire order.
    pub const ALL: [Self; 3] = [Self::Auto, Self::Selection, Self::Canvas];

    /// Returns the lowercase wire name (`"auto"`, `"selection"`, or `"canvas"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Selection => "selection",
            Self::Canvas => "canvas",
        }
    }

    /// Parses a lowercase wire name into a [`TransformTarget`].
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|target| target.as_str() == raw)
    }
}

/// Discrete viewport zoom adjustment step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ZoomStep {
    /// Zoom in one discrete step.
    In,
    /// Zoom out one discrete step.
    Out,
    /// Reset zoom to default 1:1 / preset scale.
    Reset,
}

impl ZoomStep {
    /// All supported discrete zoom steps in canonical wire order.
    pub const ALL: [Self; 3] = [Self::In, Self::Out, Self::Reset];

    /// Returns the lowercase wire name (`"in"`, `"out"`, or `"reset"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
            Self::Reset => "reset",
        }
    }

    /// Parses a lowercase wire name into a [`ZoomStep`].
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|step| step.as_str() == raw)
    }
}

/// Viewport zoom adjustment requested via either an explicit factor or a discrete step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoomAction {
    /// Explicit zoom multiplier in [`MIN_ZOOM`]..=[`MAX_ZOOM`].
    Factor(f64),
    /// Discrete zoom step.
    Step(ZoomStep),
}

/// Shared parameters for creating a blank canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasSpec {
    /// Canvas width in pixels.
    pub width: u32,
    /// Canvas height in pixels.
    pub height: u32,
    /// Optional fill color (surface defaults to white/background when `None`).
    pub fill: Option<Color>,
}

/// Shared parameters for a freehand pencil or eraser stroke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrokeSpec {
    /// Freehand stroke tool (`Pencil` or `Eraser`).
    pub tool: StrokeTool,
    /// Optional stroke color override.
    pub color: Option<Color>,
    /// Brush diameter in pixels (`MIN_BRUSH_SIZE..=MAX_BRUSH_SIZE`).
    pub size: u16,
    /// Brush stamp tip shape.
    pub tip: BrushTip,
    /// Ordered polyline vertices (`1..=MAX_STROKE_POINTS`).
    pub points: Vec<Point>,
}

/// Shared parameters for drawing a line, rectangle, or ellipse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeSpec {
    /// Shape primitive kind.
    pub kind: ShapeKind,
    /// Starting corner or endpoint.
    pub from: Point,
    /// Ending corner or endpoint.
    pub to: Point,
    /// Optional outline/foreground color override.
    pub color: Option<Color>,
    /// Outline/filled/both fill behavior.
    pub fill_mode: FillMode,
    /// Optional interior color override when `fill_mode` is `Both`.
    pub fill_color: Option<Color>,
    /// Outline thickness in pixels (`MIN_BRUSH_SIZE..=MAX_BRUSH_SIZE`).
    pub thickness: u16,
}

/// Shared parameters for rendering bitmap text onto a canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSpec {
    /// Top-left anchor X coordinate in canvas pixels.
    pub x: i32,
    /// Top-left anchor Y coordinate in canvas pixels.
    pub y: i32,
    /// Text content (1..=`MAX_TEXT_CHARS`).
    pub text: String,
    /// Integer glyph scale multiplier (`MIN_TEXT_SCALE..=MAX_TEXT_SCALE`).
    pub scale: u32,
    /// Optional foreground text color override.
    pub color: Option<Color>,
    /// Horizontal multi-line text alignment.
    pub align: TextAlign,
    /// Outline width in pixels (`0..=MAX_OUTLINE_WIDTH`).
    pub outline_width: u32,
    /// Optional outline color override.
    pub outline_color: Option<Color>,
}

/// Shared parameters for placing a PNG file onto the active canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasPlaceSpec {
    /// Source PNG file path.
    pub path: String,
    /// Optional top-left placement coordinate.
    pub at: Option<Point>,
    /// Commit immediately instead of creating a floating selection.
    pub commit: bool,
}

/// Shared parameters for resizing the active canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasResizeSpec {
    /// Target canvas width in pixels.
    pub width: u32,
    /// Target canvas height in pixels.
    pub height: u32,
    /// Resize algorithm.
    pub mode: ResizeMode,
    /// Optional background fill color for exposed crop pixels.
    pub fill: Option<Color>,
}

/// Shared parameters for flood-filling contiguous matching pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawFillSpec {
    /// Seed pixel X coordinate.
    pub x: i32,
    /// Seed pixel Y coordinate.
    pub y: i32,
    /// Optional fill color override.
    pub color: Option<Color>,
}

/// Shared parameters for sampling a pixel color into a palette slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EyedropperSpec {
    /// Sample pixel X coordinate.
    pub x: i32,
    /// Sample pixel Y coordinate.
    pub y: i32,
    /// Target color slot.
    pub slot: ColorSlot,
}

/// Coarse functional family for a [`PaintOperation`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationGroup {
    /// Server readiness check.
    Health,
    /// Document/canvas metadata snapshot.
    State,
    /// Canvas lifecycle and geometry operations.
    Canvas,
    /// Drawing and color-sampling operations.
    Draw,
    /// Active selection and clipboard operations.
    Selection,
    /// Whole-image or selection pixel transforms.
    Transform,
    /// History undo/redo operations.
    History,
    /// Viewport zoom adjustments.
    View,
}

/// Unified typed operation shared by `crust-cli` and the `crust-api` server decoder.
#[derive(Debug, Clone, PartialEq)]
pub enum PaintOperation {
    /// Authenticated API server health probe.
    Health,
    /// Read current document/canvas state.
    State,
    /// Create a blank canvas.
    CanvasNew(CanvasSpec),
    /// Open a PNG file from disk into the active canvas.
    CanvasOpen(String),
    /// Place a PNG file onto the active canvas with alpha compositing.
    CanvasPlace(CanvasPlaceSpec),
    /// Save the active canvas to disk.
    CanvasSave(Option<String>),
    /// Resize the active canvas by cropping or stretching.
    CanvasResize(CanvasResizeSpec),
    /// Clear the active canvas to a solid color.
    CanvasClear(Option<Color>),
    /// Draw a freehand stroke across ordered integer points.
    DrawStroke(StrokeSpec),
    /// Draw a line, rectangle, or ellipse.
    DrawShape(ShapeSpec),
    /// Flood-fill contiguous matching pixels starting at `(x, y)`.
    DrawFill(DrawFillSpec),
    /// Render bitmap text onto the canvas.
    DrawText(TextSpec),
    /// Sample a pixel color into a palette slot.
    DrawEyedropper(EyedropperSpec),
    /// Set or replace the active rectangular selection.
    SelectionSet {
        /// Selection origin X coordinate.
        x: i32,
        /// Selection origin Y coordinate.
        y: i32,
        /// Selection width in pixels.
        width: u32,
        /// Selection height in pixels.
        height: u32,
    },
    /// Translate the active selection by `(dx, dy)`.
    SelectionMove {
        /// Horizontal offset in pixels.
        dx: i32,
        /// Vertical offset in pixels.
        dy: i32,
    },
    /// Commit the floating selection onto the canvas.
    SelectionCommit,
    /// Cancel the active selection.
    SelectionCancel,
    /// Cut the active selection into the clipboard.
    SelectionCut,
    /// Copy the active selection into the clipboard.
    SelectionCopy,
    /// Paste clipboard contents as a floating selection.
    SelectionPaste {
        /// Optional top-left destination coordinate.
        at: Option<Point>,
        /// Optional scaled target `(width, height)` in pixels.
        size: Option<(u32, u32)>,
        /// Optional alpha-blending override (`None` keeps surface default).
        alpha: Option<bool>,
    },
    /// Resize the active selection contents.
    SelectionResize {
        /// Target width in pixels.
        width: u32,
        /// Target height in pixels.
        height: u32,
    },
    /// Clear pixels inside the active selection.
    SelectionDelete,
    /// Crop the canvas to the active selection bounds.
    SelectionCrop,
    /// Apply a pixel or geometric transformation.
    Transform {
        /// Transformation to apply.
        operation: ImageTransform,
        /// Surface target (`Auto`, `Selection`, or `Canvas`).
        target: TransformTarget,
    },
    /// Undo one or more history steps.
    HistoryUndo {
        /// Number of steps to undo (`MIN_HISTORY_STEPS..=MAX_HISTORY_STEPS`).
        steps: u32,
    },
    /// Redo one or more history steps.
    HistoryRedo {
        /// Number of steps to redo (`MIN_HISTORY_STEPS..=MAX_HISTORY_STEPS`).
        steps: u32,
    },
    /// Adjust viewport zoom by factor or discrete step.
    ViewZoom {
        /// Requested zoom action.
        action: ZoomAction,
    },
}

impl PaintOperation {
    /// Returns the canonical catalogue [`OperationId`] for this operation.
    #[must_use]
    pub const fn operation_id(&self) -> OperationId {
        match self {
            Self::Health => OperationId::Health,
            Self::State => OperationId::StateGet,
            Self::CanvasNew(_) => OperationId::CanvasNew,
            Self::CanvasOpen(_) => OperationId::CanvasOpen,
            Self::CanvasPlace(_) => OperationId::CanvasPlace,
            Self::CanvasSave(_) => OperationId::CanvasSave,
            Self::CanvasResize(_) => OperationId::CanvasResize,
            Self::CanvasClear(_) => OperationId::CanvasClear,
            Self::DrawStroke(_) => OperationId::DrawStroke,
            Self::DrawShape(_) => OperationId::DrawShape,
            Self::DrawFill(_) => OperationId::DrawFill,
            Self::DrawText(_) => OperationId::DrawText,
            Self::DrawEyedropper(_) => OperationId::DrawEyedropper,
            Self::SelectionSet { .. } => OperationId::SelectionSet,
            Self::SelectionMove { .. } => OperationId::SelectionMove,
            Self::SelectionCommit => OperationId::SelectionCommit,
            Self::SelectionCancel => OperationId::SelectionCancel,
            Self::SelectionCut => OperationId::SelectionCut,
            Self::SelectionCopy => OperationId::SelectionCopy,
            Self::SelectionPaste { .. } => OperationId::SelectionPaste,
            Self::SelectionResize { .. } => OperationId::SelectionResize,
            Self::SelectionDelete => OperationId::SelectionDelete,
            Self::SelectionCrop => OperationId::SelectionCrop,
            Self::Transform { .. } => OperationId::TransformApply,
            Self::HistoryUndo { .. } => OperationId::HistoryUndo,
            Self::HistoryRedo { .. } => OperationId::HistoryRedo,
            Self::ViewZoom { .. } => OperationId::ViewZoom,
        }
    }

    /// Returns the coarse [`OperationGroup`] for dispatching this operation.
    #[must_use]
    pub const fn group(&self) -> OperationGroup {
        match self {
            Self::Health => OperationGroup::Health,
            Self::State => OperationGroup::State,
            Self::CanvasNew(_)
            | Self::CanvasOpen(_)
            | Self::CanvasPlace(_)
            | Self::CanvasSave(_)
            | Self::CanvasResize(_)
            | Self::CanvasClear(_) => OperationGroup::Canvas,
            Self::DrawStroke(_)
            | Self::DrawShape(_)
            | Self::DrawFill(_)
            | Self::DrawText(_)
            | Self::DrawEyedropper(_) => OperationGroup::Draw,
            Self::SelectionSet { .. }
            | Self::SelectionMove { .. }
            | Self::SelectionCommit
            | Self::SelectionCancel
            | Self::SelectionCut
            | Self::SelectionCopy
            | Self::SelectionPaste { .. }
            | Self::SelectionResize { .. }
            | Self::SelectionDelete
            | Self::SelectionCrop => OperationGroup::Selection,
            Self::Transform { .. } => OperationGroup::Transform,
            Self::HistoryUndo { .. } | Self::HistoryRedo { .. } => OperationGroup::History,
            Self::ViewZoom { .. } => OperationGroup::View,
        }
    }
}

/// Freehand stroke tool vocabulary shared across CLI, HTTP API, MCP, and core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StrokeTool {
    /// Freehand brush stroke defaulting to the primary color.
    #[default]
    Pencil,
    /// Freehand erase stroke defaulting to the secondary color.
    Eraser,
}

impl StrokeTool {
    /// All [`StrokeTool`] variants in canonical UI/schema order.
    pub const ALL: [Self; 2] = [Self::Pencil, Self::Eraser];

    /// Returns the canonical wire name (`"pencil"` or `"eraser"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.to_tool().as_str()
    }

    /// Parses a canonical wire name into a [`StrokeTool`].
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.as_str() == raw)
    }

    /// Converts this stroke tool to its corresponding [`Tool`] variant.
    #[must_use]
    pub const fn to_tool(self) -> Tool {
        match self {
            Self::Pencil => Tool::Pencil,
            Self::Eraser => Tool::Eraser,
        }
    }

    /// Resolves the default drawing color from `primary` and `secondary`.
    #[must_use]
    pub const fn default_color(self, primary: Color, secondary: Color) -> Color {
        match self {
            Self::Pencil => primary,
            Self::Eraser => secondary,
        }
    }
}

/// Geometric shape kind shared across CLI, HTTP API, MCP, preview, and commit paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    /// Straight line segment between two endpoints.
    Line,
    /// Axis-aligned rectangle defined by two opposite corners.
    Rect,
    /// Axis-aligned ellipse inscribed in a bounding box.
    Ellipse,
}

impl ShapeKind {
    /// All [`ShapeKind`] variants in canonical UI/schema order.
    pub const ALL: [Self; 3] = [Self::Line, Self::Rect, Self::Ellipse];

    /// Returns the canonical wire name (`"line"`, `"rect"`, or `"ellipse"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.to_tool().as_str()
    }

    /// Parses a canonical wire name into a [`ShapeKind`].
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
    }

    /// Converts this shape kind to its corresponding [`Tool`] variant.
    #[must_use]
    pub const fn to_tool(self) -> Tool {
        match self {
            Self::Line => Tool::Line,
            Self::Rect => Tool::Rect,
            Self::Ellipse => Tool::Ellipse,
        }
    }

    /// Extracts a [`ShapeKind`] from `tool`, or `None` for non-shape tools.
    #[must_use]
    pub const fn from_tool(tool: Tool) -> Option<Self> {
        match tool {
            Tool::Line => Some(Self::Line),
            Tool::Rect => Some(Self::Rect),
            Tool::Ellipse => Some(Self::Ellipse),
            Tool::Pencil
            | Tool::Eraser
            | Tool::Fill
            | Tool::Eyedropper
            | Tool::Select
            | Tool::Text => None,
        }
    }
}

/// Fill behavior for closed shapes (`Rect` and `Ellipse`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FillMode {
    /// Draw only the shape outline.
    #[default]
    Outline,
    /// Draw only the filled shape interior.
    Filled,
    /// Draw the filled interior first, then stroke the outline on top.
    Both,
}

impl FillMode {
    /// All [`FillMode`] variants in canonical UI/schema order.
    pub const ALL: [Self; 3] = [Self::Outline, Self::Filled, Self::Both];

    /// Returns the canonical wire name (`"outline"`, `"filled"`, or `"both"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Outline => "outline",
            Self::Filled => "filled",
            Self::Both => "both",
        }
    }

    /// Parses a canonical wire name into a [`FillMode`].
    #[must_use]
    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.as_str() == raw)
    }

    /// Maps a boolean fill toggle to [`FillMode::Filled`] or [`FillMode::Outline`].
    #[must_use]
    pub const fn from_filled(filled: bool) -> Self {
        if filled { Self::Filled } else { Self::Outline }
    }
}

/// Fully resolved parameters for [`Canvas::draw_shape`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeParams {
    /// Shape primitive to rasterize.
    pub kind: ShapeKind,
    /// Starting corner or line endpoint.
    pub from: Point,
    /// Ending corner or line endpoint.
    pub to: Point,
    /// Outline stroke thickness in pixels (shapes always use a round tip).
    pub thickness: u16,
    /// Fill mode applied to closed shapes (`Line` ignores fill settings).
    pub fill_mode: FillMode,
    /// Resolved color used for the outline or line segment.
    pub outline_color: Color,
    /// Resolved color used for the filled interior.
    pub interior_color: Color,
}

impl ShapeParams {
    /// Resolves optional caller colors against the surface's `primary` and `secondary` palette.
    ///
    /// `Filled` defaults its interior color to the resolved outline color, while `Both` defaults
    /// its interior color to `secondary` so the outline remains visible over the fill.
    #[must_use]
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors the flat wire parameters shared by CLI and HTTP API shape commands"
    )]
    pub const fn resolve(
        kind: ShapeKind,
        from: Point,
        to: Point,
        thickness: u16,
        fill_mode: FillMode,
        color: Option<Color>,
        fill_color: Option<Color>,
        primary: Color,
        secondary: Color,
    ) -> Self {
        let outline_color = match color {
            Some(explicit) => explicit,
            None => primary,
        };
        let interior_color = match fill_color {
            Some(explicit) => explicit,
            None => match fill_mode {
                FillMode::Both => secondary,
                FillMode::Outline | FillMode::Filled => outline_color,
            },
        };
        Self {
            kind,
            from,
            to,
            thickness,
            fill_mode,
            outline_color,
            interior_color,
        }
    }

    /// Builds single-color shape parameters matching a [`StrokeStyle`] (`filled` toggle + size).
    #[must_use]
    pub const fn single_color(
        kind: ShapeKind,
        from: Point,
        to: Point,
        color: Color,
        style: StrokeStyle,
    ) -> Self {
        Self {
            kind,
            from,
            to,
            thickness: style.size,
            fill_mode: FillMode::from_filled(style.filled),
            outline_color: color,
            interior_color: color,
        }
    }
}

impl Canvas {
    /// Returns `true` if any stamp or segment in `points` reaches inside the canvas bounds.
    #[must_use]
    pub fn stroke_polyline_reaches_canvas(&self, points: &[Point], style: StrokeStyle) -> bool {
        let Some(&first) = points.first() else {
            return false;
        };
        if self.stroke_reaches_canvas(first, first, style) {
            return true;
        }
        points
            .iter()
            .copied()
            .zip(points.iter().copied().skip(1))
            .any(|(from, to)| self.stroke_reaches_canvas(from, to, style))
    }

    /// Draws a polyline stroke by stamping the first point and then connecting each consecutive
    /// pair of points with [`Canvas::draw_line`]. Empty slices are a no-op.
    pub fn draw_stroke(&mut self, points: &[Point], color: Color, style: StrokeStyle) {
        let Some(&first) = points.first() else {
            return;
        };
        self.draw_brush_stamp_styled(first, color, style);
        for (from, to) in points.iter().copied().zip(points.iter().copied().skip(1)) {
            self.draw_line(from, to, color, style);
        }
    }

    /// Renders a whole geometric shape with its resolved [`ShapeParams`].
    ///
    /// Shapes always use round stroke thickness (`StrokeStyle::new(params.thickness, ...)`). For
    /// [`FillMode::Both`], the filled interior is rasterized before the outline so the border sits
    /// cleanly on top.
    pub fn draw_shape(&mut self, params: ShapeParams) {
        let outline_style = StrokeStyle::new(params.thickness, false);
        let filled_style = StrokeStyle::new(params.thickness, true);
        match params.kind {
            ShapeKind::Line => {
                self.draw_line(params.from, params.to, params.outline_color, outline_style);
            }
            ShapeKind::Rect => match params.fill_mode {
                FillMode::Outline => {
                    self.draw_rect(params.from, params.to, params.outline_color, outline_style);
                }
                FillMode::Filled => {
                    self.draw_rect(params.from, params.to, params.interior_color, filled_style);
                }
                FillMode::Both => {
                    self.draw_rect(params.from, params.to, params.interior_color, filled_style);
                    self.draw_rect(params.from, params.to, params.outline_color, outline_style);
                }
            },
            ShapeKind::Ellipse => match params.fill_mode {
                FillMode::Outline => {
                    self.draw_ellipse(params.from, params.to, params.outline_color, outline_style);
                }
                FillMode::Filled => {
                    self.draw_ellipse(params.from, params.to, params.interior_color, filled_style);
                }
                FillMode::Both => {
                    self.draw_ellipse(params.from, params.to, params.interior_color, filled_style);
                    self.draw_ellipse(params.from, params.to, params.outline_color, outline_style);
                }
            },
        }
    }

    /// Expands this canvas to at least `geom`'s projected dimensions using `expand_fill`
    /// without ever shrinking newer canvas dimensions.
    ///
    /// # Errors
    /// Returns [`CanvasError`] if resizing to the projected dimensions fails.
    pub fn expand_for_placement(
        &mut self,
        geom: PlacementGeometry,
        expand_fill: Color,
    ) -> Result<(), CanvasError> {
        let target_w = self.width().max(geom.projected_width);
        let target_h = self.height().max(geom.projected_height);
        if target_w > self.width() || target_h > self.height() {
            self.resize(target_w, target_h, expand_fill)?;
        }
        Ok(())
    }

    /// Applies `patch` at `origin` using Porter-Duff `source-over` alpha compositing when
    /// `composite_alpha` is `true`, or opaque replacement blitting otherwise.
    pub fn apply_placement_patch(
        &mut self,
        origin: Point,
        patch: &SelectionBuffer,
        composite_alpha: bool,
    ) {
        let _ = if composite_alpha {
            self.composite_region(origin, patch)
        } else {
            self.blit_region(origin, patch)
        };
    }

    /// Validates placement geometry, expands the canvas with `expand_fill` if needed, and
    /// alpha-composites `overlay` directly at `origin`.
    ///
    /// # Errors
    /// Returns an error message without mutating `self` if placement geometry is invalid
    /// (does not intersect projected canvas, overflow, or oversized target dimensions), `overlay`
    /// cannot be copied into a selection buffer, or canvas expansion fails.
    pub fn place_canvas(
        &mut self,
        overlay: &Self,
        origin: Point,
        expand_fill: Color,
    ) -> Result<(), String> {
        let geom = compute_placement_geometry(
            self.width(),
            self.height(),
            overlay.width(),
            overlay.height(),
            origin,
        )
        .map_err(str::to_owned)?;
        let region = overlay
            .to_selection_buffer()
            .ok_or_else(|| "source image dimensions exceed bounds".to_owned())?;
        self.expand_for_placement(geom, expand_fill)
            .map_err(|err| err.to_string())?;
        self.apply_placement_patch(origin, &region, true);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
