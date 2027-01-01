//! Shared operation catalogue defining routes, fields, wire enums, bounds, and surface mappings.
//!
//! `crust-cli`, `crust-mcp`, `crust-app`'s HTTP API decoder, and the `OpenAPI` parity tests all
//! derive from [`OPERATIONS`] so names, wire values, bounds, and dependencies live in one place.

use crate::canvas::ResizeMode;
use crate::io::MAX_PNG_DIMENSION;
use crate::ops::{
    ColorSlot, FillMode, MAX_BRUSH_SIZE, MAX_HISTORY_STEPS, MAX_STROKE_POINTS, MAX_ZOOM,
    MIN_BRUSH_SIZE, MIN_HISTORY_STEPS, MIN_ZOOM, ShapeKind, StrokeTool, TransformTarget, ZoomStep,
};
use crate::text::{MAX_OUTLINE_WIDTH, MAX_TEXT_CHARS, MAX_TEXT_SCALE, MIN_TEXT_SCALE, TextAlign};
use crate::tools::BrushTip;
use crate::transforms::ImageTransform;

/// Canonical identifier for every operation across `OpenAPI`, CLI, MCP, and desktop API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationId {
    /// `GET /openapi.yaml`.
    OpenApiSpec,
    /// `GET /v1/health`.
    Health,
    /// `GET /v1/meta`.
    Meta,
    /// `GET /v1/updates/check`.
    UpdatesCheck,
    /// `GET /v1/state`.
    StateGet,
    /// `GET /v1/canvas/png`.
    CanvasPng,
    /// `POST /v1/canvas/new`.
    CanvasNew,
    /// `POST /v1/canvas/open`.
    CanvasOpen,
    /// `POST /v1/canvas/place`.
    CanvasPlace,
    /// `POST /v1/canvas/save`.
    CanvasSave,
    /// `POST /v1/canvas/resize`.
    CanvasResize,
    /// `POST /v1/canvas/clear`.
    CanvasClear,
    /// `POST /v1/draw/stroke`.
    DrawStroke,
    /// `POST /v1/draw/shape`.
    DrawShape,
    /// `POST /v1/draw/fill`.
    DrawFill,
    /// `POST /v1/draw/text`.
    DrawText,
    /// `POST /v1/draw/eyedropper`.
    DrawEyedropper,
    /// `POST /v1/selection/set`.
    SelectionSet,
    /// `POST /v1/selection/move`.
    SelectionMove,
    /// `POST /v1/selection/commit`.
    SelectionCommit,
    /// `POST /v1/selection/cancel`.
    SelectionCancel,
    /// `POST /v1/selection/cut`.
    SelectionCut,
    /// `POST /v1/selection/copy`.
    SelectionCopy,
    /// `POST /v1/selection/paste`.
    SelectionPaste,
    /// `POST /v1/selection/resize`.
    SelectionResize,
    /// `POST /v1/selection/delete`.
    SelectionDelete,
    /// `POST /v1/selection/crop`.
    SelectionCrop,
    /// `POST /v1/transform`.
    TransformApply,
    /// `POST /v1/history/undo`.
    HistoryUndo,
    /// `POST /v1/history/redo`.
    HistoryRedo,
    /// `POST /v1/view/zoom`.
    ViewZoom,
}

/// HTTP method used by an operation in `crust-api` and `openapi/crust-api.yaml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HttpMethod {
    /// HTTP `GET`.
    Get,
    /// HTTP `POST`.
    Post,
}

impl HttpMethod {
    /// Returns the uppercase HTTP method token (`"GET"` or `"POST"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

/// Canonical wire-value enum descriptor owned by `crust-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WireEnum {
    /// [`ResizeMode`] (`crop`, `stretch`).
    ResizeMode,
    /// [`StrokeTool`] (`pencil`, `eraser`).
    StrokeTool,
    /// [`BrushTip`] (`round`, `square`, `pixel_1px`, `diamond`, `dither`).
    BrushTip,
    /// [`ShapeKind`] (`line`, `rect`, `ellipse`).
    ShapeKind,
    /// [`FillMode`] (`outline`, `filled`, `both`).
    FillMode,
    /// [`TextAlign`] (`left`, `center`, `right`).
    TextAlign,
    /// [`ColorSlot`] (`primary`, `secondary`).
    ColorSlot,
    /// [`ImageTransform`] (`flip_horizontal`, ...).
    ImageTransform,
    /// [`TransformTarget`] (`auto`, `selection`, `canvas`).
    TransformTarget,
    /// [`ZoomStep`] (`in`, `out`, `reset`).
    ZoomStep,
}

const RESIZE_MODE_VALUES: &[&str] = &[ResizeMode::Crop.as_str(), ResizeMode::Stretch.as_str()];
const STROKE_TOOL_VALUES: &[&str] = &[StrokeTool::Pencil.as_str(), StrokeTool::Eraser.as_str()];
const BRUSH_TIP_VALUES: &[&str] = &[
    BrushTip::Round.as_str(),
    BrushTip::Square.as_str(),
    BrushTip::Pixel1px.as_str(),
    BrushTip::Diamond.as_str(),
    BrushTip::Dither.as_str(),
];
const SHAPE_KIND_VALUES: &[&str] = &[
    ShapeKind::Line.as_str(),
    ShapeKind::Rect.as_str(),
    ShapeKind::Ellipse.as_str(),
];
const FILL_MODE_VALUES: &[&str] = &[
    FillMode::Outline.as_str(),
    FillMode::Filled.as_str(),
    FillMode::Both.as_str(),
];
const TEXT_ALIGN_VALUES: &[&str] = &[
    TextAlign::Left.as_str(),
    TextAlign::Center.as_str(),
    TextAlign::Right.as_str(),
];
const COLOR_SLOT_VALUES: &[&str] = &[ColorSlot::Primary.as_str(), ColorSlot::Secondary.as_str()];
const IMAGE_TRANSFORM_VALUES: &[&str] = &[
    ImageTransform::FlipHorizontal.as_str(),
    ImageTransform::FlipVertical.as_str(),
    ImageTransform::Rotate90Cw.as_str(),
    ImageTransform::Rotate90Ccw.as_str(),
    ImageTransform::Rotate180.as_str(),
    ImageTransform::InvertColors.as_str(),
];
const TRANSFORM_TARGET_VALUES: &[&str] = &[
    TransformTarget::Auto.as_str(),
    TransformTarget::Selection.as_str(),
    TransformTarget::Canvas.as_str(),
];
const ZOOM_STEP_VALUES: &[&str] = &[
    ZoomStep::In.as_str(),
    ZoomStep::Out.as_str(),
    ZoomStep::Reset.as_str(),
];

impl WireEnum {
    /// Returns the canonical wire strings for this enum in schema order.
    #[must_use]
    pub const fn wire_values(self) -> &'static [&'static str] {
        match self {
            Self::ResizeMode => RESIZE_MODE_VALUES,
            Self::StrokeTool => STROKE_TOOL_VALUES,
            Self::BrushTip => BRUSH_TIP_VALUES,
            Self::ShapeKind => SHAPE_KIND_VALUES,
            Self::FillMode => FILL_MODE_VALUES,
            Self::TextAlign => TEXT_ALIGN_VALUES,
            Self::ColorSlot => COLOR_SLOT_VALUES,
            Self::ImageTransform => IMAGE_TRANSFORM_VALUES,
            Self::TransformTarget => TRANSFORM_TARGET_VALUES,
            Self::ZoomStep => ZOOM_STEP_VALUES,
        }
    }
}

/// JSON/`OpenAPI` field type and validation bounds shared across surfaces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldType {
    /// Signed/unsigned integer with optional inclusive bounds.
    Integer {
        /// Inclusive minimum value.
        min: Option<i64>,
        /// Inclusive maximum value.
        max: Option<i64>,
    },
    /// Floating-point number with optional inclusive bounds.
    Number {
        /// Inclusive minimum value.
        min: Option<f64>,
        /// Inclusive maximum value.
        max: Option<f64>,
    },
    /// UTF-8 string with optional character length bounds.
    String {
        /// Inclusive minimum length in characters.
        min_len: Option<usize>,
        /// Inclusive maximum length in characters.
        max_len: Option<usize>,
    },
    /// Nullable UTF-8 string (`["string", "null"]`).
    NullableString {
        /// Inclusive minimum length when non-null.
        min_len: Option<usize>,
    },
    /// Hex RGBA color string (`#RRGGBB` or `#RRGGBBAA`).
    RgbaHex,
    /// JSON boolean flag.
    Boolean,
    /// Integer `{ x, y }` coordinate object.
    Point,
    /// Non-empty ordered list of `{ x, y }` coordinates.
    PointArray {
        /// Minimum item count.
        min_items: usize,
        /// Maximum item count.
        max_items: usize,
    },
    /// String constrained to a [`WireEnum`]'s canonical values.
    Enum(WireEnum),
}

/// How an MCP/catalogue field maps to `crust-cli` command-line flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliArgKind {
    /// Scalar value flag (`--flag <val>`).
    FlagValue(&'static str),
    /// Presence boolean flag (`--flag` emitted only when `true`).
    FlagBool(&'static str),
    /// Coordinate value flag (`--flag x,y`).
    FlagPoint(&'static str),
    /// JSON-encoded point array flag (`--flag '[...]'`).
    FlagPointsJson(&'static str),
}

/// Descriptor for a single operation field across API, MCP, and CLI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldSpec {
    /// Canonical JSON field name.
    pub name: &'static str,
    /// Short human-readable description used in MCP tool schemas.
    pub description: &'static str,
    /// Type and numeric/length/enum constraints.
    pub kind: FieldType,
    /// Whether this field belongs to the HTTP API JSON request body.
    pub in_api: bool,
    /// Whether this field is required in the HTTP API JSON request body.
    pub api_required: bool,
    /// Whether this field is required in the MCP tool input schema.
    pub mcp_required: bool,
    /// How `crust-mcp` forwards this field to `crust-cli`.
    pub cli_arg: CliArgKind,
}

/// Canonical specification for a single operation in the shared catalogue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OperationSpec {
    /// Unique operation identifier.
    pub id: OperationId,
    /// HTTP method (`GET` or `POST`).
    pub method: HttpMethod,
    /// Versioned HTTP path (e.g. `"/v1/canvas/new"`).
    pub path: &'static str,
    /// Whether Bearer authentication is required.
    pub auth_required: bool,
    /// Whether `requestBody.required` is `true` in `OpenAPI`.
    pub request_required: bool,
    /// `crust-cli` subcommand argv prefix (empty for non-CLI server-only routes).
    pub cli_command: &'static [&'static str],
    /// MCP tool name (`None` for `/openapi.yaml`).
    pub mcp_name: Option<&'static str>,
    /// Short tool description shown in MCP `tools/list`.
    pub mcp_description: &'static str,
    /// Whether MCP accepts optional offline `--file` targeting.
    pub supports_file: bool,
    /// Ordered field specifications.
    pub fields: &'static [FieldSpec],
    /// Coupled field dependencies (`trigger -> required companions`).
    pub dependent_required: &'static [(&'static str, &'static [&'static str])],
    /// Mutually exclusive required alternatives (`oneOf` single-key branches).
    pub one_of_required: &'static [&'static str],
}

impl OperationSpec {
    /// Returns `true` when `name` is a documented HTTP API request field for this operation.
    #[must_use]
    pub fn has_api_field(&self, name: &str) -> bool {
        self.fields.iter().any(|f| f.in_api && f.name == name)
    }
}

const fn field(
    name: &'static str,
    description: &'static str,
    kind: FieldType,
    cli_arg: CliArgKind,
    flags: (bool, bool, bool),
) -> FieldSpec {
    FieldSpec {
        name,
        description,
        kind,
        in_api: flags.0,
        api_required: flags.1,
        mcp_required: flags.2,
        cli_arg,
    }
}

const fn req(
    name: &'static str,
    desc: &'static str,
    kind: FieldType,
    cli_arg: CliArgKind,
) -> FieldSpec {
    field(name, desc, kind, cli_arg, (true, true, true))
}

const fn opt(
    name: &'static str,
    desc: &'static str,
    kind: FieldType,
    cli_arg: CliArgKind,
) -> FieldSpec {
    field(name, desc, kind, cli_arg, (true, false, false))
}

const fn api_req(
    name: &'static str,
    desc: &'static str,
    kind: FieldType,
    cli_arg: CliArgKind,
) -> FieldSpec {
    field(name, desc, kind, cli_arg, (true, true, false))
}

const fn local_opt(
    name: &'static str,
    desc: &'static str,
    kind: FieldType,
    cli_arg: CliArgKind,
) -> FieldSpec {
    field(name, desc, kind, cli_arg, (false, false, false))
}

const fn get_op(
    id: OperationId,
    path: &'static str,
    cli_command: &'static [&'static str],
    mcp_name: Option<&'static str>,
    mcp_description: &'static str,
    fields: &'static [FieldSpec],
) -> OperationSpec {
    OperationSpec {
        id,
        method: HttpMethod::Get,
        path,
        auth_required: true,
        request_required: false,
        cli_command,
        mcp_name,
        mcp_description,
        supports_file: false,
        fields,
        dependent_required: &[],
        one_of_required: &[],
    }
}

const fn post_op(
    id: OperationId,
    path: &'static str,
    cli_command: &'static [&'static str],
    mcp_name: &'static str,
    mcp_description: &'static str,
    fields: &'static [FieldSpec],
) -> OperationSpec {
    OperationSpec {
        id,
        method: HttpMethod::Post,
        path,
        auth_required: true,
        request_required: false,
        cli_command,
        mcp_name: Some(mcp_name),
        mcp_description,
        supports_file: false,
        fields,
        dependent_required: &[],
        one_of_required: &[],
    }
}

impl OperationSpec {
    const fn req_body(mut self) -> Self {
        self.request_required = true;
        self
    }

    const fn with_file(mut self) -> Self {
        self.supports_file = true;
        self
    }

    const fn no_auth(mut self) -> Self {
        self.auth_required = false;
        self
    }

    const fn with_deps(mut self, deps: &'static [(&'static str, &'static [&'static str])]) -> Self {
        self.dependent_required = deps;
        self
    }

    const fn with_one_of(mut self, alts: &'static [&'static str]) -> Self {
        self.one_of_required = alts;
        self
    }
}

const DIM_TYPE: FieldType = FieldType::Integer {
    min: Some(1),
    max: Some(MAX_PNG_DIMENSION as i64),
};
const UNBOUNDED_INT: FieldType = FieldType::Integer {
    min: None,
    max: None,
};
const POSITIVE_INT: FieldType = FieldType::Integer {
    min: Some(1),
    max: None,
};
const BRUSH_SIZE_TYPE: FieldType = FieldType::Integer {
    min: Some(MIN_BRUSH_SIZE as i64),
    max: Some(MAX_BRUSH_SIZE as i64),
};
const HISTORY_STEPS_TYPE: FieldType = FieldType::Integer {
    min: Some(MIN_HISTORY_STEPS as i64),
    max: Some(MAX_HISTORY_STEPS as i64),
};
const ZOOM_FACTOR_TYPE: FieldType = FieldType::Number {
    min: Some(MIN_ZOOM as f64),
    max: Some(MAX_ZOOM as f64),
};
const NON_EMPTY_PATH: FieldType = FieldType::String {
    min_len: Some(1),
    max_len: None,
};
const TEXT_BODY: FieldType = FieldType::String {
    min_len: Some(1),
    max_len: Some(MAX_TEXT_CHARS),
};
const TEXT_SCALE_TYPE: FieldType = FieldType::Integer {
    min: Some(MIN_TEXT_SCALE as i64),
    max: Some(MAX_TEXT_SCALE as i64),
};
const OUTLINE_WIDTH_TYPE: FieldType = FieldType::Integer {
    min: Some(0),
    max: Some(MAX_OUTLINE_WIDTH as i64),
};
const STROKE_POINTS_TYPE: FieldType = FieldType::PointArray {
    min_items: 1,
    max_items: MAX_STROKE_POINTS,
};
const FREE_STR: FieldType = FieldType::String {
    min_len: None,
    max_len: None,
};

const WIDTH_DIM_FIELD: FieldSpec = req(
    "width",
    "Canvas width in pixels (1..=16384; combined width * height * 4 <= 64 MiB)",
    DIM_TYPE,
    CliArgKind::FlagValue("--width"),
);
const HEIGHT_DIM_FIELD: FieldSpec = req(
    "height",
    "Canvas height in pixels (1..=16384; combined width * height * 4 <= 64 MiB)",
    DIM_TYPE,
    CliArgKind::FlagValue("--height"),
);
const FILL_COLOR_FIELD: FieldSpec = opt(
    "fill",
    "Optional fill hex color (#RRGGBB or #RRGGBBAA)",
    FieldType::RgbaHex,
    CliArgKind::FlagValue("--fill"),
);
const DRAW_COLOR_FIELD: FieldSpec = opt(
    "color",
    "Hex color (#RRGGBB or #RRGGBBAA)",
    FieldType::RgbaHex,
    CliArgKind::FlagValue("--color"),
);
const X_COORD_FIELD: FieldSpec = req(
    "x",
    "X coordinate in pixels",
    UNBOUNDED_INT,
    CliArgKind::FlagValue("--x"),
);
const Y_COORD_FIELD: FieldSpec = req(
    "y",
    "Y coordinate in pixels",
    UNBOUNDED_INT,
    CliArgKind::FlagValue("--y"),
);

const CANVAS_NEW_FIELDS: &[FieldSpec] = &[WIDTH_DIM_FIELD, HEIGHT_DIM_FIELD, FILL_COLOR_FIELD];
const CANVAS_OPEN_FIELDS: &[FieldSpec] = &[req(
    "path",
    "Source PNG file path",
    NON_EMPTY_PATH,
    CliArgKind::FlagValue("--path"),
)];
const CANVAS_PLACE_FIELDS: &[FieldSpec] = &[
    req(
        "path",
        "Source PNG file path",
        NON_EMPTY_PATH,
        CliArgKind::FlagValue("--path"),
    ),
    opt(
        "at",
        "Optional top-left placement {x,y} (default 0,0)",
        FieldType::Point,
        CliArgKind::FlagPoint("--at"),
    ),
    opt(
        "commit",
        "Live sessions only: commit immediately instead of leaving a floating selection (default false). When file is supplied, placement is always saved immediately and commit=false is rejected.",
        FieldType::Boolean,
        CliArgKind::FlagBool("--commit"),
    ),
];
const CANVAS_SAVE_FIELDS: &[FieldSpec] = &[opt(
    "path",
    "Optional destination PNG path",
    FieldType::NullableString { min_len: Some(1) },
    CliArgKind::FlagValue("--path"),
)];
const CANVAS_RESIZE_FIELDS: &[FieldSpec] = &[
    WIDTH_DIM_FIELD,
    HEIGHT_DIM_FIELD,
    opt(
        "mode",
        "Resize algorithm",
        FieldType::Enum(WireEnum::ResizeMode),
        CliArgKind::FlagValue("--mode"),
    ),
    FILL_COLOR_FIELD,
];
const CANVAS_CLEAR_FIELDS: &[FieldSpec] = &[FILL_COLOR_FIELD];
const CANVAS_PNG_FIELDS: &[FieldSpec] = &[local_opt(
    "out",
    "Optional output PNG file path",
    FREE_STR,
    CliArgKind::FlagValue("--out"),
)];
const DRAW_STROKE_FIELDS: &[FieldSpec] = &[
    api_req(
        "tool",
        "Stroke tool",
        FieldType::Enum(WireEnum::StrokeTool),
        CliArgKind::FlagValue("--tool"),
    ),
    DRAW_COLOR_FIELD,
    opt(
        "size",
        "Brush diameter in pixels (1..=64)",
        BRUSH_SIZE_TYPE,
        CliArgKind::FlagValue("--size"),
    ),
    opt(
        "tip",
        "Brush tip shape (pixel_1px ignores size and stamps 1x1)",
        FieldType::Enum(WireEnum::BrushTip),
        CliArgKind::FlagValue("--tip"),
    ),
    req(
        "points",
        "Ordered {x,y} points (1..=10000)",
        STROKE_POINTS_TYPE,
        CliArgKind::FlagPointsJson("--points"),
    ),
];
const DRAW_SHAPE_FIELDS: &[FieldSpec] = &[
    req(
        "kind",
        "Shape primitive",
        FieldType::Enum(WireEnum::ShapeKind),
        CliArgKind::FlagValue("--kind"),
    ),
    req(
        "from",
        "Starting pixel corner/endpoint",
        FieldType::Point,
        CliArgKind::FlagPoint("--from"),
    ),
    req(
        "to",
        "Ending pixel corner/endpoint",
        FieldType::Point,
        CliArgKind::FlagPoint("--to"),
    ),
    DRAW_COLOR_FIELD,
    opt(
        "fill_mode",
        "Fill style",
        FieldType::Enum(WireEnum::FillMode),
        CliArgKind::FlagValue("--fill-mode"),
    ),
    opt(
        "fill_color",
        "Interior hex color when fill_mode is both",
        FieldType::RgbaHex,
        CliArgKind::FlagValue("--fill-color"),
    ),
    opt(
        "thickness",
        "Outline stroke width (1..=64)",
        BRUSH_SIZE_TYPE,
        CliArgKind::FlagValue("--thickness"),
    ),
];
const DRAW_FILL_FIELDS: &[FieldSpec] = &[X_COORD_FIELD, Y_COORD_FIELD, DRAW_COLOR_FIELD];
const DRAW_TEXT_FIELDS: &[FieldSpec] = &[
    X_COORD_FIELD,
    Y_COORD_FIELD,
    req(
        "text",
        "Text string to render (1..=4096 chars)",
        TEXT_BODY,
        CliArgKind::FlagValue("--text"),
    ),
    opt(
        "scale",
        "Bitmap scale factor (1..=16)",
        TEXT_SCALE_TYPE,
        CliArgKind::FlagValue("--scale"),
    ),
    DRAW_COLOR_FIELD,
    opt(
        "align",
        "Horizontal alignment",
        FieldType::Enum(WireEnum::TextAlign),
        CliArgKind::FlagValue("--align"),
    ),
    opt(
        "outline_width",
        "Outline stroke width in pixels (0..=8)",
        OUTLINE_WIDTH_TYPE,
        CliArgKind::FlagValue("--outline-width"),
    ),
    opt(
        "outline_color",
        "Outline hex color (#RRGGBB or #RRGGBBAA)",
        FieldType::RgbaHex,
        CliArgKind::FlagValue("--outline-color"),
    ),
];
const DRAW_EYEDROPPER_FIELDS: &[FieldSpec] = &[
    X_COORD_FIELD,
    Y_COORD_FIELD,
    opt(
        "slot",
        "Palette slot",
        FieldType::Enum(WireEnum::ColorSlot),
        CliArgKind::FlagValue("--slot"),
    ),
];
const SELECTION_SET_FIELDS: &[FieldSpec] = &[
    req(
        "x",
        "Top-left X coordinate",
        UNBOUNDED_INT,
        CliArgKind::FlagValue("--x"),
    ),
    req(
        "y",
        "Top-left Y coordinate",
        UNBOUNDED_INT,
        CliArgKind::FlagValue("--y"),
    ),
    req(
        "width",
        "Selection width (>= 1)",
        POSITIVE_INT,
        CliArgKind::FlagValue("--width"),
    ),
    req(
        "height",
        "Selection height (>= 1)",
        POSITIVE_INT,
        CliArgKind::FlagValue("--height"),
    ),
];
const SELECTION_MOVE_FIELDS: &[FieldSpec] = &[
    req(
        "dx",
        "Horizontal offset",
        UNBOUNDED_INT,
        CliArgKind::FlagValue("--dx"),
    ),
    req(
        "dy",
        "Vertical offset",
        UNBOUNDED_INT,
        CliArgKind::FlagValue("--dy"),
    ),
];
const SELECTION_PASTE_FIELDS: &[FieldSpec] = &[
    opt(
        "at",
        "Optional destination {x,y}",
        FieldType::Point,
        CliArgKind::FlagPoint("--at"),
    ),
    opt(
        "width",
        "Optional scaled width (1..=16384)",
        DIM_TYPE,
        CliArgKind::FlagValue("--width"),
    ),
    opt(
        "height",
        "Optional scaled height (1..=16384)",
        DIM_TYPE,
        CliArgKind::FlagValue("--height"),
    ),
    opt(
        "alpha",
        "Use Porter-Duff source-over alpha compositing",
        FieldType::Boolean,
        CliArgKind::FlagBool("--alpha"),
    ),
];
const SELECTION_PASTE_DEPS: &[(&str, &[&str])] = &[("width", &["height"]), ("height", &["width"])];
const SELECTION_RESIZE_FIELDS: &[FieldSpec] = &[
    req(
        "width",
        "Target width in pixels (1..=16384)",
        DIM_TYPE,
        CliArgKind::FlagValue("--width"),
    ),
    req(
        "height",
        "Target height in pixels (1..=16384)",
        DIM_TYPE,
        CliArgKind::FlagValue("--height"),
    ),
];
const TRANSFORM_FIELDS: &[FieldSpec] = &[
    req(
        "operation",
        "Image transform",
        FieldType::Enum(WireEnum::ImageTransform),
        CliArgKind::FlagValue("--op"),
    ),
    opt(
        "target",
        "Transform scope",
        FieldType::Enum(WireEnum::TransformTarget),
        CliArgKind::FlagValue("--target"),
    ),
];
const HISTORY_UNDO_FIELDS: &[FieldSpec] = &[opt(
    "steps",
    "Steps to undo (1..=100)",
    HISTORY_STEPS_TYPE,
    CliArgKind::FlagValue("--steps"),
)];
const HISTORY_REDO_FIELDS: &[FieldSpec] = &[opt(
    "steps",
    "Steps to redo (1..=100)",
    HISTORY_STEPS_TYPE,
    CliArgKind::FlagValue("--steps"),
)];
const VIEW_ZOOM_FIELDS: &[FieldSpec] = &[
    opt(
        "factor",
        "Zoom factor in 0.25..=16.0",
        ZOOM_FACTOR_TYPE,
        CliArgKind::FlagValue("--factor"),
    ),
    opt(
        "step",
        "Relative zoom step",
        FieldType::Enum(WireEnum::ZoomStep),
        CliArgKind::FlagValue("--step"),
    ),
];

/// Complete canonical operation catalogue across `OpenAPI`, CLI, MCP, and `crust-api`.
pub const OPERATIONS: &[OperationSpec] = &[
    get_op(OperationId::OpenApiSpec, "/openapi.yaml", &[], None, "", &[]).no_auth(),
    get_op(OperationId::Health, "/v1/health", &["health"], Some("health"), "Check live crust-app OpenAPI server health.", &[]),
    get_op(OperationId::StateGet, "/v1/state", &["state"], Some("state_get"), "Inspect canvas dimensions, dirty flag, active tool, undo depth, and selection.", &[]).with_file(),
    get_op(OperationId::Meta, "/v1/meta", &["version"], Some("crust_get_meta"), "Return Crust version, license, target, repository, releases, and wiki URLs offline.", &[]),
    get_op(OperationId::UpdatesCheck, "/v1/updates/check", &["update", "check"], Some("crust_check_updates"), "Explicitly check GitHub Releases for a newer version of Crust.", &[]),
    post_op(OperationId::CanvasNew, "/v1/canvas/new", &["canvas", "new"], "canvas_new", "Create a blank canvas of size width x height (1..=16384 per side, width * height * 4 <= 64 MiB).", CANVAS_NEW_FIELDS).req_body().with_file(),
    post_op(OperationId::CanvasOpen, "/v1/canvas/open", &["canvas", "open"], "canvas_open", "Open a PNG file from disk into the active canvas.", CANVAS_OPEN_FIELDS).req_body().with_file(),
    post_op(OperationId::CanvasPlace, "/v1/canvas/place", &["canvas", "place"], "canvas_place", "Import and place a PNG file onto the active canvas with alpha compositing.", CANVAS_PLACE_FIELDS).req_body().with_file(),
    post_op(OperationId::CanvasSave, "/v1/canvas/save", &["canvas", "save"], "canvas_save", "Save the active canvas to disk.", CANVAS_SAVE_FIELDS).with_file(),
    post_op(OperationId::CanvasResize, "/v1/canvas/resize", &["canvas", "resize"], "canvas_resize", "Resize the canvas using crop or nearest-neighbor stretch (1..=16384 per side, width * height * 4 <= 64 MiB).", CANVAS_RESIZE_FIELDS).req_body().with_file(),
    post_op(OperationId::CanvasClear, "/v1/canvas/clear", &["canvas", "clear"], "canvas_clear", "Clear the canvas to a solid color.", CANVAS_CLEAR_FIELDS).with_file(),
    get_op(OperationId::CanvasPng, "/v1/canvas/png", &["canvas", "png"], Some("canvas_png"), "Export the canvas as PNG bytes (base64 JSON or written to disk).", CANVAS_PNG_FIELDS).with_file(),
    post_op(OperationId::DrawStroke, "/v1/draw/stroke", &["draw", "stroke"], "draw_stroke", "Draw a pencil or eraser stroke across ordered integer points.", DRAW_STROKE_FIELDS).req_body().with_file(),
    post_op(OperationId::DrawShape, "/v1/draw/shape", &["draw", "shape"], "draw_shape", "Draw a line, rectangle, or ellipse between two points.", DRAW_SHAPE_FIELDS).req_body().with_file(),
    post_op(OperationId::DrawFill, "/v1/draw/fill", &["draw", "fill"], "draw_fill", "Flood-fill contiguous matching pixels starting at (x, y).", DRAW_FILL_FIELDS).req_body().with_file(),
    post_op(OperationId::DrawText, "/v1/draw/text", &["draw", "text"], "draw_text", "Stamp bitmap text onto the canvas at (x, y).", DRAW_TEXT_FIELDS).req_body().with_file(),
    post_op(OperationId::DrawEyedropper, "/v1/draw/eyedropper", &["draw", "eyedropper"], "draw_eyedropper", "Sample pixel color at (x, y) into primary or secondary slot.", DRAW_EYEDROPPER_FIELDS).req_body().with_file(),
    post_op(OperationId::SelectionSet, "/v1/selection/set", &["select", "set"], "selection_set", "Set active rectangular selection on the live desktop canvas.", SELECTION_SET_FIELDS).req_body(),
    post_op(OperationId::SelectionMove, "/v1/selection/move", &["select", "move"], "selection_move", "Offset the floating selection by (dx, dy) pixels.", SELECTION_MOVE_FIELDS).req_body(),
    post_op(OperationId::SelectionCommit, "/v1/selection/commit", &["select", "commit"], "selection_commit", "Commit active floating selection.", &[]),
    post_op(OperationId::SelectionCancel, "/v1/selection/cancel", &["select", "cancel"], "selection_cancel", "Cancel active selection.", &[]),
    post_op(OperationId::SelectionCut, "/v1/selection/cut", &["select", "cut"], "selection_cut", "Cut selected pixels to clipboard.", &[]),
    post_op(OperationId::SelectionCopy, "/v1/selection/copy", &["select", "copy"], "selection_copy", "Copy selected pixels to clipboard.", &[]),
    post_op(OperationId::SelectionPaste, "/v1/selection/paste", &["select", "paste"], "selection_paste", "Paste clipboard image into floating selection.", SELECTION_PASTE_FIELDS).with_deps(SELECTION_PASTE_DEPS),
    post_op(OperationId::SelectionResize, "/v1/selection/resize", &["select", "resize"], "selection_resize", "Resize active or floating selection using nearest-neighbor resampling.", SELECTION_RESIZE_FIELDS).req_body(),
    post_op(OperationId::SelectionDelete, "/v1/selection/delete", &["select", "delete"], "selection_delete", "Delete pixels inside active selection.", &[]),
    post_op(OperationId::SelectionCrop, "/v1/selection/crop", &["select", "crop"], "selection_crop", "Crop canvas to active selection bounds.", &[]),
    post_op(OperationId::TransformApply, "/v1/transform", &["transform"], "transform_apply", "Flip, rotate, or invert colors of selection or entire canvas.", TRANSFORM_FIELDS).req_body().with_file(),
    post_op(OperationId::HistoryUndo, "/v1/history/undo", &["history", "undo"], "history_undo", "Undo recent canvas edit steps in the live desktop session.", HISTORY_UNDO_FIELDS),
    post_op(OperationId::HistoryRedo, "/v1/history/redo", &["history", "redo"], "history_redo", "Redo previously undone canvas edit steps in the live desktop session.", HISTORY_REDO_FIELDS),
    post_op(OperationId::ViewZoom, "/v1/view/zoom", &["view", "zoom"], "view_zoom", "Set exact zoom factor or step zoom in/out/reset in live desktop session.", VIEW_ZOOM_FIELDS).req_body().with_one_of(&["factor", "step"]),
];

/// Looks up the canonical [`OperationSpec`] for `id`.
#[must_use]
pub fn operation(id: OperationId) -> Option<&'static OperationSpec> {
    OPERATIONS.iter().find(|spec| spec.id == id)
}

/// Looks up the canonical [`OperationSpec`] matching an HTTP `path`.
#[must_use]
pub fn find_by_path(path: &str) -> Option<&'static OperationSpec> {
    OPERATIONS.iter().find(|spec| spec.path == path)
}

/// Looks up the canonical [`OperationSpec`] matching an MCP tool `name`.
#[must_use]
pub fn find_by_mcp_name(name: &str) -> Option<&'static OperationSpec> {
    OPERATIONS.iter().find(|spec| spec.mcp_name == Some(name))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{OPERATIONS, OperationId, WireEnum, find_by_mcp_name, find_by_path, operation};
    use crate::canvas::ResizeMode;
    use crate::ops::{ColorSlot, FillMode, ShapeKind, StrokeTool, TransformTarget, ZoomStep};
    use crate::text::TextAlign;
    use crate::tools::BrushTip;
    use crate::transforms::ImageTransform;

    #[test]
    fn catalogue_entries_are_unique_and_lookup_helpers_round_trip() {
        let mut paths = BTreeSet::new();
        let mut mcp_names = BTreeSet::new();
        for spec in OPERATIONS {
            assert!(paths.insert(spec.path), "duplicate path {}", spec.path);
            assert_eq!(find_by_path(spec.path), Some(spec));
            assert_eq!(operation(spec.id), Some(spec));
            if let Some(name) = spec.mcp_name {
                assert!(mcp_names.insert(name), "duplicate mcp name {name}");
                assert_eq!(find_by_mcp_name(name), Some(spec));
            }
        }
        assert_eq!(OPERATIONS.len(), 31);
        assert_eq!(mcp_names.len(), 30);
        assert_eq!(
            operation(OperationId::OpenApiSpec).unwrap().path,
            "/openapi.yaml"
        );
    }

    #[test]
    fn wire_enum_tables_match_core_all_and_from_wire_round_trips() {
        let check = |w: WireEnum, expected: Vec<&str>| {
            assert_eq!(w.wire_values(), expected.as_slice());
        };
        check(
            WireEnum::ResizeMode,
            ResizeMode::ALL
                .into_iter()
                .map(ResizeMode::as_str)
                .collect(),
        );
        check(
            WireEnum::StrokeTool,
            StrokeTool::ALL
                .into_iter()
                .map(StrokeTool::as_str)
                .collect(),
        );
        check(
            WireEnum::BrushTip,
            BrushTip::ALL.into_iter().map(BrushTip::as_str).collect(),
        );
        check(
            WireEnum::ShapeKind,
            ShapeKind::ALL.into_iter().map(ShapeKind::as_str).collect(),
        );
        check(
            WireEnum::FillMode,
            FillMode::ALL.into_iter().map(FillMode::as_str).collect(),
        );
        check(
            WireEnum::TextAlign,
            TextAlign::ALL.into_iter().map(TextAlign::as_str).collect(),
        );
        check(
            WireEnum::ColorSlot,
            ColorSlot::ALL.into_iter().map(ColorSlot::as_str).collect(),
        );
        check(
            WireEnum::ImageTransform,
            ImageTransform::ALL
                .into_iter()
                .map(ImageTransform::as_str)
                .collect(),
        );
        check(
            WireEnum::TransformTarget,
            TransformTarget::ALL
                .into_iter()
                .map(TransformTarget::as_str)
                .collect(),
        );
        check(
            WireEnum::ZoomStep,
            ZoomStep::ALL.into_iter().map(ZoomStep::as_str).collect(),
        );
        for v in ImageTransform::ALL {
            assert_eq!(ImageTransform::from_wire(v.as_str()), Some(v));
            assert_eq!(
                ImageTransform::from_wire_or_kebab(&v.as_str().replace('_', "-")),
                Some(v)
            );
        }
        assert_eq!(ResizeMode::from_wire("crop"), Some(ResizeMode::Crop));
        assert_eq!(
            ColorSlot::from_wire("secondary"),
            Some(ColorSlot::Secondary)
        );
        assert_eq!(
            TransformTarget::from_wire("auto"),
            Some(TransformTarget::Auto)
        );
        assert_eq!(ZoomStep::from_wire("reset"), Some(ZoomStep::Reset));
    }
}
