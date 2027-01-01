//! Typed MCP tool schemas and deterministic `crust-cli --json` argv builders.

use crust_core::{BrushTip, FillMode, ShapeKind, StrokeTool};
use serde_json::{Map, Value, json};

struct ToolSpec {
    name: &'static str,
    description: &'static str,
    properties: Value,
    required: &'static [&'static str],
}

fn prop_str(desc: &str) -> Value {
    json!({"type": "string", "description": desc})
}

fn prop_enum(desc: &str, variants: &[&str]) -> Value {
    json!({"type": "string", "description": desc, "enum": variants})
}

fn prop_int(desc: &str, min: Option<i64>, max: Option<i64>) -> Value {
    let mut obj = json!({"type": "integer", "description": desc});
    if let Some(map) = obj.as_object_mut() {
        if let Some(lo) = min {
            map.insert("minimum".to_owned(), Value::from(lo));
        }
        if let Some(hi) = max {
            map.insert("maximum".to_owned(), Value::from(hi));
        }
    }
    obj
}

fn prop_point(desc: &str) -> Value {
    json!({
        "type": "object",
        "description": desc,
        "properties": {"x": {"type": "integer"}, "y": {"type": "integer"}},
        "required": ["x", "y"]
    })
}

fn with_file(mut props: Map<String, Value>) -> Value {
    props.insert(
        "file".to_owned(),
        prop_str("Optional PNG path for offline headless execution (--file)"),
    );
    Value::Object(props)
}

fn object_props(pairs: &[(&str, Value)]) -> Map<String, Value> {
    let mut map = Map::with_capacity(pairs.len().saturating_add(1));
    for (k, v) in pairs {
        map.insert((*k).to_owned(), v.clone());
    }
    map
}

fn meta_tools() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "health",
            description: "Check live crust-app OpenAPI server health.",
            properties: json!({}),
            required: &[],
        },
        ToolSpec {
            name: "state_get",
            description: "Inspect canvas dimensions, dirty flag, active tool, undo depth, and selection.",
            properties: with_file(Map::new()),
            required: &[],
        },
        ToolSpec {
            name: "crust_get_meta",
            description: "Return Crust version, license, target, repository, releases, and wiki URLs offline.",
            properties: json!({}),
            required: &[],
        },
        ToolSpec {
            name: "crust_check_updates",
            description: "Explicitly check GitHub Releases for a newer version of Crust.",
            properties: json!({}),
            required: &[],
        },
    ]
}

fn canvas_tools() -> Vec<ToolSpec> {
    let dim_w = prop_int(
        "Canvas width in pixels (1..=16384; combined width * height * 4 <= 64 MiB)",
        Some(1),
        Some(16384),
    );
    let dim_h = prop_int(
        "Canvas height in pixels (1..=16384; combined width * height * 4 <= 64 MiB)",
        Some(1),
        Some(16384),
    );
    let fill = prop_str("Optional fill hex color (#RRGGBB or #RRGGBBAA)");
    vec![
        ToolSpec {
            name: "canvas_new",
            description: "Create a blank canvas of size width x height (1..=16384 per side, width * height * 4 <= 64 MiB).",
            properties: with_file(object_props(&[
                ("width", dim_w.clone()),
                ("height", dim_h.clone()),
                ("fill", fill.clone()),
            ])),
            required: &["width", "height"],
        },
        ToolSpec {
            name: "canvas_open",
            description: "Open a PNG file from disk into the active canvas.",
            properties: with_file(object_props(&[("path", prop_str("Source PNG file path"))])),
            required: &["path"],
        },
        ToolSpec {
            name: "canvas_place",
            description: "Import and place a PNG file onto the active canvas with alpha compositing.",
            properties: with_file(object_props(&[
                ("path", prop_str("Source PNG file path")),
                (
                    "at",
                    prop_point("Optional top-left placement {x,y} (default 0,0)"),
                ),
                (
                    "commit",
                    json!({"type": "boolean", "description": "Live sessions only: commit immediately instead of leaving a floating selection (default false). When file is supplied, placement is always saved immediately and commit=false is rejected."}),
                ),
            ])),
            required: &["path"],
        },
        ToolSpec {
            name: "canvas_save",
            description: "Save the active canvas to disk.",
            properties: with_file(object_props(&[(
                "path",
                prop_str("Optional destination PNG path"),
            )])),
            required: &[],
        },
        ToolSpec {
            name: "canvas_resize",
            description: "Resize the canvas using crop or nearest-neighbor stretch (1..=16384 per side, width * height * 4 <= 64 MiB).",
            properties: with_file(object_props(&[
                ("width", dim_w),
                ("height", dim_h),
                ("mode", prop_enum("Resize algorithm", &["crop", "stretch"])),
                ("fill", fill.clone()),
            ])),
            required: &["width", "height"],
        },
        ToolSpec {
            name: "canvas_clear",
            description: "Clear the canvas to a solid color.",
            properties: with_file(object_props(&[("fill", fill)])),
            required: &[],
        },
        ToolSpec {
            name: "canvas_png",
            description: "Export the canvas as PNG bytes (base64 JSON or written to disk).",
            properties: with_file(object_props(&[(
                "out",
                prop_str("Optional output PNG file path"),
            )])),
            required: &[],
        },
    ]
}

fn coord_props() -> (Value, Value) {
    (
        prop_int("X coordinate in pixels", None, None),
        prop_int("Y coordinate in pixels", None, None),
    )
}

fn color_prop() -> Value {
    prop_str("Hex color (#RRGGBB or #RRGGBBAA)")
}

fn draw_tools() -> Vec<ToolSpec> {
    let color = color_prop();
    let (px, py) = coord_props();
    let tip_values: Vec<&'static str> = BrushTip::ALL.into_iter().map(BrushTip::as_str).collect();
    let tip = prop_enum(
        "Brush tip shape (pixel_1px ignores size and stamps 1x1)",
        &tip_values,
    );
    let stroke_tools: Vec<&'static str> = StrokeTool::ALL
        .into_iter()
        .map(StrokeTool::as_str)
        .collect();
    let shape_kinds: Vec<&'static str> =
        ShapeKind::ALL.into_iter().map(ShapeKind::as_str).collect();
    let fill_modes: Vec<&'static str> = FillMode::ALL.into_iter().map(FillMode::as_str).collect();
    vec![
        ToolSpec {
            name: "draw_stroke",
            description: "Draw a pencil or eraser stroke across ordered integer points.",
            properties: with_file(object_props(&[
                ("tool", prop_enum("Stroke tool", &stroke_tools)),
                ("color", color.clone()),
                (
                    "size",
                    prop_int("Brush diameter in pixels (1..=64)", Some(1), Some(64)),
                ),
                ("tip", tip),
                (
                    "points",
                    json!({"type": "array", "description": "Ordered {x,y} points (1..=10000)", "items": prop_point("Canvas pixel point")}),
                ),
            ])),
            required: &["points"],
        },
        ToolSpec {
            name: "draw_shape",
            description: "Draw a line, rectangle, or ellipse between two points.",
            properties: with_file(object_props(&[
                ("kind", prop_enum("Shape primitive", &shape_kinds)),
                ("from", prop_point("Starting pixel corner/endpoint")),
                ("to", prop_point("Ending pixel corner/endpoint")),
                ("color", color.clone()),
                ("fill_mode", prop_enum("Fill style", &fill_modes)),
                (
                    "fill_color",
                    prop_str("Interior hex color when fill_mode is both"),
                ),
                (
                    "thickness",
                    prop_int("Outline stroke width (1..=64)", Some(1), Some(64)),
                ),
            ])),
            required: &["kind", "from", "to"],
        },
        ToolSpec {
            name: "draw_fill",
            description: "Flood-fill contiguous matching pixels starting at (x, y).",
            properties: with_file(object_props(&[
                ("x", px.clone()),
                ("y", py.clone()),
                ("color", color),
            ])),
            required: &["x", "y"],
        },
        draw_text_tool(),
        ToolSpec {
            name: "draw_eyedropper",
            description: "Sample pixel color at (x, y) into primary or secondary slot.",
            properties: with_file(object_props(&[
                ("x", px),
                ("y", py),
                ("slot", prop_enum("Palette slot", &["primary", "secondary"])),
            ])),
            required: &["x", "y"],
        },
    ]
}

fn draw_text_tool() -> ToolSpec {
    let (px, py) = coord_props();
    let color = color_prop();
    ToolSpec {
        name: "draw_text",
        description: "Stamp bitmap text onto the canvas at (x, y).",
        properties: with_file(object_props(&[
            ("x", px),
            ("y", py),
            ("text", prop_str("Text string to render (1..=4096 chars)")),
            (
                "scale",
                prop_int("Bitmap scale factor (1..=16)", Some(1), Some(16)),
            ),
            ("color", color),
            (
                "align",
                prop_enum("Horizontal alignment", &["left", "center", "right"]),
            ),
            (
                "outline_width",
                prop_int("Outline stroke width in pixels (0..=8)", Some(0), Some(8)),
            ),
            (
                "outline_color",
                prop_str("Outline hex color (#RRGGBB or #RRGGBBAA)"),
            ),
        ])),
        required: &["x", "y", "text"],
    }
}

fn selection_tools() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "selection_set",
            description: "Set active rectangular selection on the live desktop canvas.",
            properties: Value::Object(object_props(&[
                ("x", prop_int("Top-left X coordinate", None, None)),
                ("y", prop_int("Top-left Y coordinate", None, None)),
                ("width", prop_int("Selection width (>= 1)", Some(1), None)),
                ("height", prop_int("Selection height (>= 1)", Some(1), None)),
            ])),
            required: &["x", "y", "width", "height"],
        },
        ToolSpec {
            name: "selection_move",
            description: "Offset the floating selection by (dx, dy) pixels.",
            properties: Value::Object(object_props(&[
                ("dx", prop_int("Horizontal offset", None, None)),
                ("dy", prop_int("Vertical offset", None, None)),
            ])),
            required: &["dx", "dy"],
        },
        ToolSpec {
            name: "selection_commit",
            description: "Commit active floating selection.",
            properties: json!({}),
            required: &[],
        },
        ToolSpec {
            name: "selection_cancel",
            description: "Cancel active selection.",
            properties: json!({}),
            required: &[],
        },
        ToolSpec {
            name: "selection_cut",
            description: "Cut selected pixels to clipboard.",
            properties: json!({}),
            required: &[],
        },
        ToolSpec {
            name: "selection_copy",
            description: "Copy selected pixels to clipboard.",
            properties: json!({}),
            required: &[],
        },
        ToolSpec {
            name: "selection_paste",
            description: "Paste clipboard image into floating selection.",
            properties: Value::Object(object_props(&[
                ("at", prop_point("Optional destination {x,y}")),
                (
                    "width",
                    prop_int("Optional scaled width (1..=16384)", Some(1), Some(16384)),
                ),
                (
                    "height",
                    prop_int("Optional scaled height (1..=16384)", Some(1), Some(16384)),
                ),
                (
                    "alpha",
                    json!({"type": "boolean", "description": "Use Porter-Duff source-over alpha compositing"}),
                ),
            ])),
            required: &[],
        },
        ToolSpec {
            name: "selection_resize",
            description: "Resize active or floating selection using nearest-neighbor resampling.",
            properties: Value::Object(object_props(&[
                (
                    "width",
                    prop_int("Target width in pixels (1..=16384)", Some(1), Some(16384)),
                ),
                (
                    "height",
                    prop_int("Target height in pixels (1..=16384)", Some(1), Some(16384)),
                ),
            ])),
            required: &["width", "height"],
        },
        ToolSpec {
            name: "selection_delete",
            description: "Delete pixels inside active selection.",
            properties: json!({}),
            required: &[],
        },
        ToolSpec {
            name: "selection_crop",
            description: "Crop canvas to active selection bounds.",
            properties: json!({}),
            required: &[],
        },
    ]
}

fn transform_history_view_tools() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "transform_apply",
            description: "Flip, rotate, or invert colors of selection or entire canvas.",
            properties: with_file(object_props(&[
                (
                    "operation",
                    prop_enum(
                        "Image transform",
                        &[
                            "flip_horizontal",
                            "flip_vertical",
                            "rotate_90_cw",
                            "rotate_90_ccw",
                            "rotate_180",
                            "invert_colors",
                        ],
                    ),
                ),
                (
                    "target",
                    prop_enum("Transform scope", &["auto", "selection", "canvas"]),
                ),
            ])),
            required: &["operation"],
        },
        ToolSpec {
            name: "history_undo",
            description: "Undo recent canvas edit steps in the live desktop session.",
            properties: Value::Object(object_props(&[(
                "steps",
                prop_int("Steps to undo (1..=100)", Some(1), Some(100)),
            )])),
            required: &[],
        },
        ToolSpec {
            name: "history_redo",
            description: "Redo previously undone canvas edit steps in the live desktop session.",
            properties: Value::Object(object_props(&[(
                "steps",
                prop_int("Steps to redo (1..=100)", Some(1), Some(100)),
            )])),
            required: &[],
        },
        ToolSpec {
            name: "view_zoom",
            description: "Set exact zoom factor or step zoom in/out/reset in live desktop session.",
            properties: Value::Object(object_props(&[
                (
                    "factor",
                    json!({"type": "number", "description": "Zoom factor in 0.25..=16.0", "minimum": 0.25, "maximum": 16.0}),
                ),
                (
                    "step",
                    prop_enum("Relative zoom step", &["in", "out", "reset"]),
                ),
            ])),
            required: &[],
        },
    ]
}

/// Returns the complete MCP `tools/list` payload array.
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn list_tools_json() -> Value {
    let mut all = Vec::new();
    all.extend(meta_tools());
    all.extend(canvas_tools());
    all.extend(draw_tools());
    all.extend(selection_tools());
    all.extend(transform_history_view_tools());
    let defs: Vec<Value> = all
        .into_iter()
        .map(|spec| {
            json!({
                "name": spec.name,
                "description": spec.description,
                "inputSchema": {
                    "type": "object",
                    "properties": spec.properties,
                    "required": spec.required,
                    "additionalProperties": false
                }
            })
        })
        .collect();
    Value::Array(defs)
}

/// Validates and converts an MCP `tools/call` invocation into direct `crust-cli` argv flags ending in `--json`.
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn tool_call_to_argv_with_target(
    name: &str,
    args: &Value,
    has_default_file: bool,
) -> Result<Vec<String>, String> {
    let obj = match args {
        Value::Null => None,
        Value::Object(map) => Some(map),
        _ => return Err("Tool arguments must be a JSON object".to_owned()),
    };
    let map = obj.map_or_else(Map::new, Clone::clone);
    let mut cli_args = match name {
        "health" | "state_get" | "crust_get_meta" | "crust_check_updates" => build_meta_argv(name),
        "canvas_new" | "canvas_open" | "canvas_place" | "canvas_save" | "canvas_resize"
        | "canvas_clear" | "canvas_png" => build_canvas_argv(name, &map, has_default_file)?,
        "draw_stroke" | "draw_shape" | "draw_fill" | "draw_text" | "draw_eyedropper" => {
            build_draw_argv(name, &map)?
        }
        "selection_set" | "selection_move" | "selection_commit" | "selection_cancel"
        | "selection_cut" | "selection_copy" | "selection_paste" | "selection_resize"
        | "selection_delete" | "selection_crop" => build_selection_argv(name, &map)?,
        "transform_apply" | "history_undo" | "history_redo" | "view_zoom" => {
            build_misc_argv(name, &map)?
        }
        _ => return Err(format!("Unknown MCP tool '{name}'")),
    };
    if !matches!(name, "health" | "crust_get_meta" | "crust_check_updates") {
        push_opt_str(&mut cli_args, &map, "file", "--file")?;
    }
    cli_args.push("--json".to_owned());
    Ok(cli_args)
}

fn build_meta_argv(name: &str) -> Vec<String> {
    match name {
        "health" => vec!["health".to_owned()],
        "crust_get_meta" => vec!["version".to_owned()],
        "crust_check_updates" => vec!["update".to_owned(), "check".to_owned()],
        _ => vec!["state".to_owned()],
    }
}

fn build_canvas_argv(
    name: &str,
    map: &Map<String, Value>,
    has_default_file: bool,
) -> Result<Vec<String>, String> {
    let sub = name.strip_prefix("canvas_").unwrap_or(name);
    let mut argv = vec!["canvas".to_owned(), sub.to_owned()];
    match name {
        "canvas_new" => {
            push_req_int(&mut argv, map, "width", "--width")?;
            push_req_int(&mut argv, map, "height", "--height")?;
            push_opt_str(&mut argv, map, "fill", "--fill")?;
        }
        "canvas_open" => push_req_str(&mut argv, map, "path", "--path")?,
        "canvas_place" => {
            push_req_str(&mut argv, map, "path", "--path")?;
            if let Some(val) = map.get("at") {
                argv.push("--at".to_owned());
                argv.push(format_point(val, "at")?);
            }
            if let Some(val) = map.get("commit") {
                let commit = val
                    .as_bool()
                    .ok_or_else(|| "Field 'commit' must be a boolean".to_owned())?;
                if commit {
                    argv.push("--commit".to_owned());
                } else if map.contains_key("file") || has_default_file {
                    return Err(
                        "Cannot use commit=false in headless/--file mode (headless placement always saves immediately)"
                            .to_owned(),
                    );
                }
            }
        }
        "canvas_save" => push_opt_str(&mut argv, map, "path", "--path")?,
        "canvas_resize" => {
            push_req_int(&mut argv, map, "width", "--width")?;
            push_req_int(&mut argv, map, "height", "--height")?;
            push_opt_str(&mut argv, map, "mode", "--mode")?;
            push_opt_str(&mut argv, map, "fill", "--fill")?;
        }
        "canvas_clear" => push_opt_str(&mut argv, map, "fill", "--fill")?,
        "canvas_png" => push_opt_str(&mut argv, map, "out", "--out")?,
        _ => {}
    }
    Ok(argv)
}

fn build_draw_argv(name: &str, map: &Map<String, Value>) -> Result<Vec<String>, String> {
    let sub = name.strip_prefix("draw_").unwrap_or(name);
    let mut argv = vec!["draw".to_owned(), sub.to_owned()];
    match name {
        "draw_stroke" => {
            push_opt_str(&mut argv, map, "tool", "--tool")?;
            push_opt_str(&mut argv, map, "color", "--color")?;
            push_opt_int(&mut argv, map, "size", "--size")?;
            push_opt_str(&mut argv, map, "tip", "--tip")?;
            let pts = map
                .get("points")
                .and_then(Value::as_array)
                .ok_or_else(|| "Missing required 'points' array".to_owned())?;
            let encoded = serde_json::to_string(pts)
                .map_err(|err| format!("Failed serializing points: {err}"))?;
            argv.push("--points".to_owned());
            argv.push(encoded);
        }
        "draw_shape" => {
            push_req_str(&mut argv, map, "kind", "--kind")?;
            push_req_point(&mut argv, map, "from", "--from")?;
            push_req_point(&mut argv, map, "to", "--to")?;
            push_opt_str(&mut argv, map, "color", "--color")?;
            push_opt_str(&mut argv, map, "fill_mode", "--fill-mode")?;
            push_opt_str(&mut argv, map, "fill_color", "--fill-color")?;
            push_opt_int(&mut argv, map, "thickness", "--thickness")?;
        }
        "draw_fill" => {
            push_req_int(&mut argv, map, "x", "--x")?;
            push_req_int(&mut argv, map, "y", "--y")?;
            push_opt_str(&mut argv, map, "color", "--color")?;
        }
        "draw_text" => {
            push_req_int(&mut argv, map, "x", "--x")?;
            push_req_int(&mut argv, map, "y", "--y")?;
            push_req_str(&mut argv, map, "text", "--text")?;
            push_opt_int(&mut argv, map, "scale", "--scale")?;
            push_opt_str(&mut argv, map, "color", "--color")?;
            push_opt_str(&mut argv, map, "align", "--align")?;
            push_opt_int(&mut argv, map, "outline_width", "--outline-width")?;
            push_opt_str(&mut argv, map, "outline_color", "--outline-color")?;
        }
        "draw_eyedropper" => {
            push_req_int(&mut argv, map, "x", "--x")?;
            push_req_int(&mut argv, map, "y", "--y")?;
            push_opt_str(&mut argv, map, "slot", "--slot")?;
        }
        _ => {}
    }
    Ok(argv)
}

fn build_selection_argv(name: &str, map: &Map<String, Value>) -> Result<Vec<String>, String> {
    let sub = name.strip_prefix("selection_").unwrap_or(name);
    let mut argv = vec!["select".to_owned(), sub.to_owned()];
    match name {
        "selection_set" => {
            push_req_int(&mut argv, map, "x", "--x")?;
            push_req_int(&mut argv, map, "y", "--y")?;
            push_req_int(&mut argv, map, "width", "--width")?;
            push_req_int(&mut argv, map, "height", "--height")?;
        }
        "selection_move" => {
            push_req_int(&mut argv, map, "dx", "--dx")?;
            push_req_int(&mut argv, map, "dy", "--dy")?;
        }
        "selection_paste" => {
            if let Some(val) = map.get("at") {
                argv.push("--at".to_owned());
                argv.push(format_point(val, "at")?);
            }
            if map.contains_key("width") != map.contains_key("height") {
                return Err("Fields 'width' and 'height' must be provided together".to_owned());
            }
            push_opt_int(&mut argv, map, "width", "--width")?;
            push_opt_int(&mut argv, map, "height", "--height")?;
            if let Some(val) = map.get("alpha") {
                let alpha = val
                    .as_bool()
                    .ok_or_else(|| "Field 'alpha' must be a boolean".to_owned())?;
                if alpha {
                    argv.push("--alpha".to_owned());
                }
            }
        }
        "selection_resize" => {
            for (key, flag) in [("width", "--width"), ("height", "--height")] {
                let dim = map
                    .get(key)
                    .and_then(Value::as_i64)
                    .filter(|v| (1..=16_384).contains(v))
                    .ok_or_else(|| format!("Field '{key}' must be an integer in 1..=16384"))?;
                argv.push(flag.to_owned());
                argv.push(dim.to_string());
            }
        }
        _ => {}
    }
    Ok(argv)
}

fn build_misc_argv(name: &str, map: &Map<String, Value>) -> Result<Vec<String>, String> {
    match name {
        "transform_apply" => {
            let mut argv = vec!["transform".to_owned()];
            push_req_str(&mut argv, map, "operation", "--op")?;
            push_opt_str(&mut argv, map, "target", "--target")?;
            Ok(argv)
        }
        "history_undo" | "history_redo" => {
            let sub = name.strip_prefix("history_").unwrap_or(name);
            let mut argv = vec!["history".to_owned(), sub.to_owned()];
            push_opt_int(&mut argv, map, "steps", "--steps")?;
            Ok(argv)
        }
        "view_zoom" => {
            let mut argv = vec!["view".to_owned(), "zoom".to_owned()];
            match (map.get("factor"), map.get("step")) {
                (Some(f), None) => {
                    let num = f
                        .as_f64()
                        .ok_or_else(|| "'factor' must be a number".to_owned())?;
                    argv.push("--factor".to_owned());
                    argv.push(num.to_string());
                }
                (None, Some(_)) => push_req_str(&mut argv, map, "step", "--step")?,
                _ => {
                    return Err("'view_zoom' requires exactly one of 'factor' or 'step'".to_owned());
                }
            }
            Ok(argv)
        }
        _ => Err(format!("Unknown tool '{name}'")),
    }
}

fn push_req_str(
    argv: &mut Vec<String>,
    map: &Map<String, Value>,
    key: &str,
    flag: &str,
) -> Result<(), String> {
    let val = map
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Missing required string '{key}'"))?;
    argv.push(flag.to_owned());
    argv.push(val.to_owned());
    Ok(())
}

fn push_opt_str(
    argv: &mut Vec<String>,
    map: &Map<String, Value>,
    key: &str,
    flag: &str,
) -> Result<(), String> {
    if let Some(raw) = map.get(key) {
        let val = raw
            .as_str()
            .ok_or_else(|| format!("'{key}' must be a string"))?;
        argv.push(flag.to_owned());
        argv.push(val.to_owned());
    }
    Ok(())
}

fn push_req_int(
    argv: &mut Vec<String>,
    map: &Map<String, Value>,
    key: &str,
    flag: &str,
) -> Result<(), String> {
    let val = map
        .get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("Missing required integer '{key}'"))?;
    argv.push(flag.to_owned());
    argv.push(val.to_string());
    Ok(())
}

fn push_opt_int(
    argv: &mut Vec<String>,
    map: &Map<String, Value>,
    key: &str,
    flag: &str,
) -> Result<(), String> {
    if let Some(raw) = map.get(key) {
        let val = raw
            .as_i64()
            .ok_or_else(|| format!("'{key}' must be an integer"))?;
        argv.push(flag.to_owned());
        argv.push(val.to_string());
    }
    Ok(())
}

fn push_req_point(
    argv: &mut Vec<String>,
    map: &Map<String, Value>,
    key: &str,
    flag: &str,
) -> Result<(), String> {
    let raw = map
        .get(key)
        .ok_or_else(|| format!("Missing required point '{key}'"))?;
    argv.push(flag.to_owned());
    argv.push(format_point(raw, key)?);
    Ok(())
}

fn format_point(val: &Value, key: &str) -> Result<String, String> {
    let obj = val
        .as_object()
        .ok_or_else(|| format!("'{key}' must be a {{x, y}} object"))?;
    let x = obj
        .get("x")
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("'{key}.x' must be an integer"))?;
    let y = obj
        .get("y")
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("'{key}.y' must be an integer"))?;
    Ok(format!("{x},{y}"))
}
