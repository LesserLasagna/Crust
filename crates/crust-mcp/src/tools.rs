//! Typed MCP tool schemas and deterministic `crust-cli --json` argv builders derived from
//! `crust_core::catalog`.

use crust_core::catalog::{
    CliArgKind, FieldSpec, FieldType, OPERATIONS, OperationId, OperationSpec, find_by_mcp_name,
};
use serde_json::{Map, Value, json};

fn prop_point(desc: &str) -> Value {
    json!({
        "type": "object",
        "description": desc,
        "properties": {"x": {"type": "integer"}, "y": {"type": "integer"}},
        "required": ["x", "y"]
    })
}

fn field_schema(field: &FieldSpec) -> Value {
    match field.kind {
        FieldType::Integer { min, max } => {
            let mut v = json!({"type": "integer", "description": field.description});
            if let Some(m) = v.as_object_mut() {
                if let Some(lo) = min {
                    m.insert("minimum".to_owned(), Value::from(lo));
                }
                if let Some(hi) = max {
                    m.insert("maximum".to_owned(), Value::from(hi));
                }
            }
            v
        }
        FieldType::Number { min, max } => {
            let mut v = json!({"type": "number", "description": field.description});
            if let Some(m) = v.as_object_mut() {
                if let Some(lo) = min {
                    m.insert("minimum".to_owned(), json!(lo));
                }
                if let Some(hi) = max {
                    m.insert("maximum".to_owned(), json!(hi));
                }
            }
            v
        }
        FieldType::String { min_len, max_len } => {
            let mut v = json!({"type": "string", "description": field.description});
            if let Some(m) = v.as_object_mut() {
                if let Some(lo) = min_len {
                    m.insert("minLength".to_owned(), json!(lo));
                }
                if let Some(hi) = max_len {
                    m.insert("maxLength".to_owned(), json!(hi));
                }
            }
            v
        }
        FieldType::NullableString { min_len } => {
            let mut v = json!({"type": "string", "description": field.description});
            if let (Some(lo), Some(m)) = (min_len, v.as_object_mut()) {
                m.insert("minLength".to_owned(), json!(lo));
            }
            v
        }
        FieldType::RgbaHex => json!({"type": "string", "description": field.description}),
        FieldType::Boolean => json!({"type": "boolean", "description": field.description}),
        FieldType::Point => prop_point(field.description),
        FieldType::PointArray {
            min_items,
            max_items,
        } => json!({
            "type": "array",
            "description": field.description,
            "minItems": min_items,
            "maxItems": max_items,
            "items": prop_point("Canvas pixel point"),
        }),
        FieldType::Enum(wire_enum) => json!({
            "type": "string",
            "description": field.description,
            "enum": wire_enum.wire_values(),
        }),
    }
}

fn spec_to_tool_json(spec: &OperationSpec, name: &str) -> Value {
    let mut props = Map::with_capacity(spec.fields.len().saturating_add(1));
    let mut required = Vec::new();
    for field in spec.fields {
        props.insert(field.name.to_owned(), field_schema(field));
        if field.mcp_required {
            required.push(field.name);
        }
    }
    if spec.supports_file {
        props.insert(
            "file".to_owned(),
            json!({
                "type": "string",
                "description": "Optional PNG path for offline headless execution (--file)"
            }),
        );
    }
    json!({
        "name": name,
        "description": spec.mcp_description,
        "inputSchema": {
            "type": "object",
            "properties": Value::Object(props),
            "required": required,
            "additionalProperties": false,
        }
    })
}

/// Returns the complete MCP `tools/list` payload array.
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn list_tools_json() -> Value {
    Value::Array(
        OPERATIONS
            .iter()
            .filter_map(|spec| spec.mcp_name.map(|name| spec_to_tool_json(spec, name)))
            .collect(),
    )
}

/// Validates and translates an MCP `tools/call` invocation into `crust-cli` argv,
/// accounting for server-configured default `--file` targeting.
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn tool_call_to_argv_with_target(
    name: &str,
    arguments: &Value,
    has_default_file: bool,
) -> Result<Vec<String>, String> {
    let spec = find_by_mcp_name(name).ok_or_else(|| format!("Unknown MCP tool '{name}'"))?;
    let empty = Map::new();
    let map = match arguments {
        Value::Null => &empty,
        Value::Object(obj) => obj,
        _ => return Err("Tool arguments must be a JSON object".to_owned()),
    };

    if !spec.supports_file && map.contains_key("file") {
        return Err(format!(
            "Tool '{name}' does not support 'file' targeting (requires a live crust GUI session)"
        ));
    }

    if !spec.one_of_required.is_empty() {
        let count = spec
            .one_of_required
            .iter()
            .filter(|k| map.contains_key(**k))
            .count();
        if count != 1 {
            return Err(format!(
                "'{name}' requires exactly one of '{}'",
                spec.one_of_required.join("' or '")
            ));
        }
    }

    for (trigger, companions) in spec.dependent_required {
        if map.contains_key(*trigger) && companions.iter().any(|c| !map.contains_key(*c)) {
            return Err(format!(
                "Fields '{trigger}' and '{}' must be provided together",
                companions.join("', '")
            ));
        }
    }

    let mut cli_args: Vec<String> = spec.cli_command.iter().map(|s| (*s).to_owned()).collect();
    for field in spec.fields {
        append_field_argv(&mut cli_args, spec, field, map, has_default_file)?;
    }
    if spec.supports_file {
        push_opt_str(&mut cli_args, map, "file", "--file")?;
    }
    cli_args.push("--json".to_owned());
    Ok(cli_args)
}

fn append_field_argv(
    argv: &mut Vec<String>,
    spec: &OperationSpec,
    field: &FieldSpec,
    map: &Map<String, Value>,
    has_default_file: bool,
) -> Result<(), String> {
    if spec.id == OperationId::CanvasPlace
        && field.name == "commit"
        && let Some(val) = map.get("commit")
    {
        let commit = val
            .as_bool()
            .ok_or_else(|| "Field 'commit' must be a boolean".to_owned())?;
        if !commit && (map.contains_key("file") || has_default_file) {
            return Err(
                "Cannot use commit=false in headless/--file mode (headless placement always saves immediately)"
                    .to_owned(),
            );
        }
    }

    if spec.id == OperationId::SelectionResize && matches!(field.name, "width" | "height") {
        let CliArgKind::FlagValue(flag) = field.cli_arg else {
            return Err(format!("Unexpected flag mapping for '{}'", field.name));
        };
        let FieldType::Integer {
            min: Some(min_dim),
            max: Some(max_dim),
        } = field.kind
        else {
            return Err(format!(
                "Expected bounded integer field for '{}'",
                field.name
            ));
        };
        let dim = map
            .get(field.name)
            .and_then(Value::as_i64)
            .filter(|v| (min_dim..=max_dim).contains(v))
            .ok_or_else(|| {
                format!(
                    "Field '{}' must be an integer in {min_dim}..={max_dim}",
                    field.name
                )
            })?;
        argv.push(flag.to_owned());
        argv.push(dim.to_string());
        return Ok(());
    }

    match field.cli_arg {
        CliArgKind::FlagBool(flag) => {
            if let Some(val) = map.get(field.name) {
                let enabled = val
                    .as_bool()
                    .ok_or_else(|| format!("Field '{}' must be a boolean", field.name))?;
                if enabled {
                    argv.push(flag.to_owned());
                }
            }
        }
        CliArgKind::FlagPoint(flag) => {
            if field.mcp_required {
                push_req_point(argv, map, field.name, flag)?;
            } else if let Some(val) = map.get(field.name) {
                argv.push(flag.to_owned());
                argv.push(format_point(val, field.name)?);
            }
        }
        CliArgKind::FlagPointsJson(flag) => {
            let pts = map
                .get(field.name)
                .and_then(Value::as_array)
                .ok_or_else(|| format!("Missing required '{}' array", field.name))?;
            let encoded = serde_json::to_string(pts)
                .map_err(|err| format!("Failed serializing {}: {err}", field.name))?;
            argv.push(flag.to_owned());
            argv.push(encoded);
        }
        CliArgKind::FlagValue(flag) => append_scalar_flag(argv, field, map, flag)?,
    }
    Ok(())
}

fn append_scalar_flag(
    argv: &mut Vec<String>,
    field: &FieldSpec,
    map: &Map<String, Value>,
    flag: &str,
) -> Result<(), String> {
    match field.kind {
        FieldType::Integer { .. } => {
            if field.mcp_required {
                push_req_int(argv, map, field.name, flag)
            } else {
                push_opt_int(argv, map, field.name, flag)
            }
        }
        FieldType::Number { .. } => {
            if let Some(val) = map.get(field.name) {
                let num = val
                    .as_f64()
                    .ok_or_else(|| format!("'{}' must be a number", field.name))?;
                argv.push(flag.to_owned());
                argv.push(num.to_string());
            } else if field.mcp_required {
                return Err(format!("Missing required numeric field '{}'", field.name));
            }
            Ok(())
        }
        FieldType::String { .. }
        | FieldType::NullableString { .. }
        | FieldType::RgbaHex
        | FieldType::Enum(_) => {
            if field.mcp_required {
                push_req_str(argv, map, field.name, flag)
            } else {
                push_opt_str(argv, map, field.name, flag)
            }
        }
        _ => Err(format!(
            "Unsupported scalar field type for '{}'",
            field.name
        )),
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
        .ok_or_else(|| format!("Missing required string field '{key}'"))?;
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
            .ok_or_else(|| format!("Field '{key}' must be a string"))?;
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
        .ok_or_else(|| format!("Missing required integer field '{key}'"))?;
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
            .ok_or_else(|| format!("Field '{key}' must be an integer"))?;
        argv.push(flag.to_owned());
        argv.push(val.to_string());
    }
    Ok(())
}

fn format_point(val: &Value, key: &str) -> Result<String, String> {
    let obj = val
        .as_object()
        .ok_or_else(|| format!("Field '{key}' must be an object with integer x and y"))?;
    let x = obj
        .get("x")
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("Field '{key}.x' must be an integer"))?;
    let y = obj
        .get("y")
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("Field '{key}.y' must be an integer"))?;
    Ok(format!("{x},{y}"))
}

fn push_req_point(
    argv: &mut Vec<String>,
    map: &Map<String, Value>,
    key: &str,
    flag: &str,
) -> Result<(), String> {
    let val = map
        .get(key)
        .ok_or_else(|| format!("Missing required point field '{key}'"))?;
    argv.push(flag.to_owned());
    argv.push(format_point(val, key)?);
    Ok(())
}
