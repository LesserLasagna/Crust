//! Structural parity tests comparing `crust_core::catalog::OPERATIONS` directly against
//! `openapi/crust-api.yaml` on routes, fields, requiredness, dependencies, enums, and bounds.

use std::collections::BTreeSet;

use crust_core::MAX_STROKE_POINTS;
use crust_core::catalog::{FieldSpec, FieldType, OPERATIONS, OperationSpec};
use serde_json::{Value, json};

use super::handlers::OPENAPI_YAML;
use super::openapi_validator::{
    HEX_COLOR_PATTERN, OpenApiSpec, parse_openapi_spec, resolve_schema, validate_value,
};

fn check_field_matches_yaml(
    root: &Value,
    ctx: &str,
    field: &FieldSpec,
    prop_schema: &Value,
) -> Result<(), String> {
    let resolved = resolve_schema(root, prop_schema)?;
    let fctx = format!("{ctx}.{}", field.name);
    match field.kind {
        FieldType::Int32 => check_int32_schema(&resolved, &fctx)?,
        FieldType::Integer { min, max } => {
            expect_type(&resolved, "integer", &fctx)?;
            check_opt_i64(&resolved, "minimum", min, &fctx)?;
            check_opt_i64(&resolved, "maximum", max, &fctx)?;
        }
        FieldType::Number { min, max } => {
            expect_type(&resolved, "number", &fctx)?;
            check_opt_f64(&resolved, "minimum", min, &fctx)?;
            check_opt_f64(&resolved, "maximum", max, &fctx)?;
        }
        FieldType::String { min_len, max_len } => {
            expect_type(&resolved, "string", &fctx)?;
            check_opt_u64(&resolved, "minLength", min_len.map(|v| v as u64), &fctx)?;
            check_opt_u64(&resolved, "maxLength", max_len.map(|v| v as u64), &fctx)?;
        }
        FieldType::NullableString { min_len } => {
            if let Some(branches) = resolved.get("oneOf").and_then(Value::as_array) {
                check_opt_u64(&resolved, "minLength", None, &fctx)?;
                check_opt_u64(&resolved, "maxLength", None, &fctx)?;
                validate_value(root, &resolved, &Value::Null, &fctx)?;
                let mut saw_string = false;
                let mut saw_null = false;
                for branch in branches {
                    let br = resolve_schema(root, branch)?;
                    match br.get("type").and_then(Value::as_str) {
                        Some("string") if !saw_string => {
                            check_opt_u64(&br, "minLength", min_len.map(|v| v as u64), &fctx)?;
                            check_opt_u64(&br, "maxLength", None, &fctx)?;
                            saw_string = true;
                        }
                        Some("null") if !saw_null => saw_null = true,
                        other => {
                            return Err(format!(
                                "{fctx}: unexpected nullable oneOf branch {other:?}"
                            ));
                        }
                    }
                }
                if !(saw_string && saw_null && branches.len() == 2) {
                    return Err(format!(
                        "{fctx}: nullable oneOf must contain exactly string and null branches"
                    ));
                }
            } else {
                let ty = resolved.get("type");
                if ty != Some(&json!(["string", "null"])) {
                    return Err(format!(
                        "{fctx}: expected type [\"string\", \"null\"] or string/null oneOf, got {ty:?}"
                    ));
                }
                check_opt_u64(&resolved, "minLength", min_len.map(|v| v as u64), &fctx)?;
                check_opt_u64(&resolved, "maxLength", None, &fctx)?;
            }
        }
        FieldType::RgbaHex => {
            expect_type(&resolved, "string", &fctx)?;
            let actual = resolved.get("pattern").and_then(Value::as_str);
            let expected = Some(HEX_COLOR_PATTERN);
            if actual != expected {
                return Err(format!(
                    "{fctx}: hex color pattern mismatch: yaml={actual:?}, expected={expected:?}"
                ));
            }
        }
        FieldType::Boolean => expect_type(&resolved, "boolean", &fctx)?,
        FieldType::Point => check_point_schema(&resolved, &fctx)?,
        FieldType::StrokePoints => {
            expect_type(&resolved, "array", &fctx)?;
            check_opt_u64(&resolved, "minItems", Some(1), &fctx)?;
            check_opt_u64(&resolved, "maxItems", Some(MAX_STROKE_POINTS as u64), &fctx)?;
            let items = resolved
                .get("items")
                .ok_or_else(|| format!("{fctx}: array schema missing items"))?;
            let item_schema = resolve_schema(root, items)?;
            check_point_schema(&item_schema, &format!("{fctx}[]"))?;
        }
        FieldType::Enum(wire_enum) => {
            expect_type(&resolved, "string", &fctx)?;
            let yaml_vals: Vec<&str> = resolved
                .get("enum")
                .and_then(Value::as_array)
                .ok_or_else(|| format!("{fctx}: missing enum array"))?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            let expected = wire_enum.wire_values();
            if yaml_vals != expected {
                return Err(format!(
                    "{fctx}: enum mismatch: yaml={yaml_vals:?}, catalog={expected:?}"
                ));
            }
        }
    }
    Ok(())
}

fn check_int32_schema(schema: &Value, ctx: &str) -> Result<(), String> {
    expect_type(schema, "integer", ctx)?;
    if schema.get("format").and_then(Value::as_str) != Some("int32") {
        return Err(format!("{ctx}: coordinate must use format int32"));
    }
    check_opt_i64(schema, "minimum", None, ctx)?;
    check_opt_i64(schema, "maximum", None, ctx)?;
    Ok(())
}

fn check_point_schema(schema: &Value, ctx: &str) -> Result<(), String> {
    expect_type(schema, "object", ctx)?;
    if schema.get("additionalProperties").and_then(Value::as_bool) != Some(false) {
        return Err(format!("{ctx}: Point must set additionalProperties: false"));
    }
    let req = string_set(schema.get("required"))?;
    let expected: BTreeSet<&str> = ["x", "y"].into_iter().collect();
    if req != expected {
        return Err(format!("{ctx}: Point required mismatch {req:?}"));
    }
    let props = schema
        .get("properties")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{ctx}: Point missing properties object"))?;
    let keys: BTreeSet<&str> = props.keys().map(String::as_str).collect();
    if keys != expected {
        return Err(format!("{ctx}: Point properties mismatch {keys:?}"));
    }
    for coord in ["x", "y"] {
        check_int32_schema(&props[coord], &format!("{ctx}.{coord}"))?;
    }
    Ok(())
}

fn expect_type(schema: &Value, expected: &str, ctx: &str) -> Result<(), String> {
    let actual = schema.get("type").and_then(Value::as_str);
    if actual != Some(expected) {
        return Err(format!("{ctx}: expected type '{expected}', got {actual:?}"));
    }
    Ok(())
}

fn check_opt_i64(
    schema: &Value,
    key: &str,
    expected: Option<i64>,
    ctx: &str,
) -> Result<(), String> {
    let actual = schema.get(key).and_then(Value::as_i64);
    if actual != expected || (schema.get(key).is_some() && actual.is_none()) {
        return Err(format!(
            "{ctx}: '{key}' mismatch: yaml={:?}, catalog={expected:?}",
            schema.get(key)
        ));
    }
    Ok(())
}

fn check_opt_u64(
    schema: &Value,
    key: &str,
    expected: Option<u64>,
    ctx: &str,
) -> Result<(), String> {
    let actual = schema.get(key).and_then(Value::as_u64);
    if actual != expected || (schema.get(key).is_some() && actual.is_none()) {
        return Err(format!(
            "{ctx}: '{key}' mismatch: yaml={:?}, catalog={expected:?}",
            schema.get(key)
        ));
    }
    Ok(())
}

fn check_opt_f64(
    schema: &Value,
    key: &str,
    expected: Option<f64>,
    ctx: &str,
) -> Result<(), String> {
    let actual = schema.get(key).and_then(Value::as_f64);
    let eq = match (actual, expected) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-9,
        (None, None) => schema.get(key).is_none(),
        _ => false,
    };
    if !eq {
        return Err(format!(
            "{ctx}: '{key}' mismatch: yaml={:?}, catalog={expected:?}",
            schema.get(key)
        ));
    }
    Ok(())
}

fn string_set(node: Option<&Value>) -> Result<BTreeSet<&str>, String> {
    let Some(arr) = node.and_then(Value::as_array) else {
        return Ok(BTreeSet::new());
    };
    let mut out = BTreeSet::new();
    for item in arr {
        let s = item
            .as_str()
            .ok_or_else(|| format!("expected string entry, got {item}"))?;
        out.insert(s);
    }
    Ok(out)
}

fn verify_one_of_op(
    root: &Value,
    ctx: &str,
    op: &OperationSpec,
    resolved: &Value,
) -> Result<(), String> {
    if resolved.get("required").is_some() || resolved.get("dependentRequired").is_some() {
        return Err(format!(
            "{ctx}: oneOf schema must not define outer required or dependentRequired"
        ));
    }
    let branches = resolved
        .get("oneOf")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{ctx}: expected oneOf schema"))?;
    let mut seen_fields: BTreeSet<String> = BTreeSet::new();
    for branch in branches {
        let br = resolve_schema(root, branch)?;
        expect_type(&br, "object", ctx)?;
        if br.get("additionalProperties").and_then(Value::as_bool) != Some(false) {
            return Err(format!(
                "{ctx}: oneOf branch must set additionalProperties: false"
            ));
        }
        let req = string_set(br.get("required"))?;
        if req.len() != 1 {
            return Err(format!("{ctx}: oneOf branch must require exactly 1 field"));
        }
        let name = *req.iter().next().unwrap_or(&"");
        let spec_field = op
            .fields
            .iter()
            .find(|f| f.in_api && f.name == name)
            .ok_or_else(|| format!("{ctx}: oneOf field '{name}' missing from catalogue"))?;
        let prop_keys = br
            .get("properties")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{ctx}: oneOf branch missing properties object"))?
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<&str>>();
        if prop_keys != req {
            return Err(format!(
                "{ctx}: oneOf branch properties mismatch: yaml={prop_keys:?}, expected={req:?}"
            ));
        }
        let prop = br
            .get("properties")
            .and_then(|p| p.get(name))
            .ok_or_else(|| format!("{ctx}: oneOf branch missing property '{name}'"))?;
        check_field_matches_yaml(root, ctx, spec_field, prop)?;
        seen_fields.insert(name.to_owned());
    }
    let expected: BTreeSet<String> = op.one_of_required.iter().map(|s| (*s).to_owned()).collect();
    if seen_fields != expected {
        return Err(format!(
            "{ctx}: oneOf fields mismatch: yaml={seen_fields:?}, catalog={expected:?}"
        ));
    }
    let api_fields: BTreeSet<String> = op
        .fields
        .iter()
        .filter(|field| field.in_api)
        .map(|field| field.name.to_owned())
        .collect();
    if expected != api_fields {
        return Err(format!(
            "{ctx}: oneOf alternatives do not cover API fields: alternatives={expected:?}, api={api_fields:?}"
        ));
    }
    Ok(())
}

fn verify_object_op(
    root: &Value,
    ctx: &str,
    op: &OperationSpec,
    resolved: &Value,
) -> Result<(), String> {
    expect_type(resolved, "object", ctx)?;
    if resolved
        .get("additionalProperties")
        .and_then(Value::as_bool)
        != Some(false)
    {
        return Err(format!(
            "{ctx}: schema must set additionalProperties: false"
        ));
    }
    let api_fields: Vec<&FieldSpec> = op.fields.iter().filter(|f| f.in_api).collect();
    let props = resolved
        .get("properties")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{ctx}: schema missing properties object"))?;
    let yaml_keys: BTreeSet<&str> = props.keys().map(String::as_str).collect();
    let cat_keys: BTreeSet<&str> = api_fields.iter().map(|f| f.name).collect();
    if yaml_keys != cat_keys {
        return Err(format!(
            "{ctx}: fields mismatch: yaml={yaml_keys:?}, catalog={cat_keys:?}"
        ));
    }
    let yaml_req = string_set(resolved.get("required"))?;
    let cat_req: BTreeSet<&str> = api_fields
        .iter()
        .filter(|f| f.api_required)
        .map(|f| f.name)
        .collect();
    if yaml_req != cat_req {
        return Err(format!(
            "{ctx}: required mismatch: yaml={yaml_req:?}, catalog={cat_req:?}"
        ));
    }
    check_dependent_required(ctx, op, resolved)?;
    for field in api_fields {
        let prop = props
            .get(field.name)
            .ok_or_else(|| format!("{ctx}: missing property '{}'", field.name))?;
        check_field_matches_yaml(root, ctx, field, prop)?;
    }
    Ok(())
}

fn check_dependent_required(ctx: &str, op: &OperationSpec, resolved: &Value) -> Result<(), String> {
    let yaml_deps = resolved.get("dependentRequired").and_then(Value::as_object);
    if op.dependent_required.is_empty() {
        if yaml_deps.is_some() {
            return Err(format!("{ctx}: unexpected dependentRequired in YAML"));
        }
        return Ok(());
    }
    let deps_obj = yaml_deps.ok_or_else(|| format!("{ctx}: missing dependentRequired in YAML"))?;
    if deps_obj.len() != op.dependent_required.len() {
        return Err(format!(
            "{ctx}: dependentRequired count mismatch: yaml={}, catalog={}",
            deps_obj.len(),
            op.dependent_required.len()
        ));
    }
    for (trigger, companions) in op.dependent_required {
        let actual = string_set(deps_obj.get(*trigger))?;
        let expected: BTreeSet<&str> = companions.iter().copied().collect();
        if actual != expected {
            return Err(format!(
                "{ctx}: dependentRequired.{trigger} mismatch: yaml={actual:?}, catalog={expected:?}"
            ));
        }
    }
    Ok(())
}

fn verify_catalog_matches_openapi(spec: &OpenApiSpec) -> Result<(), String> {
    let cat_routes: BTreeSet<(String, String)> = OPERATIONS
        .iter()
        .map(|op| (op.method.as_str().to_owned(), op.path.to_owned()))
        .collect();
    let yaml_routes: BTreeSet<(String, String)> = spec.operations.keys().cloned().collect();
    if cat_routes != yaml_routes {
        return Err(format!(
            "route mismatch: catalog={cat_routes:?}, yaml={yaml_routes:?}"
        ));
    }
    for op in OPERATIONS {
        let key = (op.method.as_str().to_owned(), op.path.to_owned());
        let ctx = format!("{} {}", op.method.as_str(), op.path);
        let contract = spec
            .operations
            .get(&key)
            .ok_or_else(|| format!("{ctx}: missing from OpenAPI YAML"))?;
        if contract.request_required != op.request_required {
            return Err(format!(
                "{ctx}: request_required mismatch: yaml={}, catalog={}",
                contract.request_required, op.request_required
            ));
        }
        let has_api_fields = op.fields.iter().any(|f| f.in_api);
        let Some(req_schema) = &contract.request_schema else {
            if has_api_fields {
                return Err(format!("{ctx}: missing YAML request schema"));
            }
            continue;
        };
        let resolved = resolve_schema(&spec.root, req_schema)?;
        if op.one_of_required.is_empty() {
            verify_object_op(&spec.root, &ctx, op, &resolved)?;
        } else {
            verify_one_of_op(&spec.root, &ctx, op, &resolved)?;
        }
    }
    Ok(())
}

#[test]
fn openapi_yaml_matches_core_operation_catalogue() {
    let spec = parse_openapi_spec(OPENAPI_YAML).unwrap();
    verify_catalog_matches_openapi(&spec).unwrap();
}

#[test]
fn catalogue_parity_catches_route_field_enum_bound_and_dependency_drift() {
    let base = parse_openapi_spec(OPENAPI_YAML).unwrap();
    assert!(verify_catalog_matches_openapi(&base).is_ok());

    let mut bad_route = base.clone();
    bad_route
        .operations
        .remove(&("GET".to_owned(), "/v1/health".to_owned()));
    let err = verify_catalog_matches_openapi(&bad_route).unwrap_err();
    assert!(err.contains("route mismatch"), "got: {err}");

    let mut bad_field = base.clone();
    bad_field.root["components"]["schemas"]["CanvasClearRequest"]["properties"]
        .as_object_mut()
        .unwrap()
        .insert("extra".to_owned(), json!({"type": "string"}));
    let err = verify_catalog_matches_openapi(&bad_field).unwrap_err();
    assert!(err.contains("fields mismatch"), "got: {err}");

    let mut bad_enum = base.clone();
    bad_enum.root["components"]["schemas"]["BrushTip"]["enum"] = json!(["round", "star"]);
    let err = verify_catalog_matches_openapi(&bad_enum).unwrap_err();
    assert!(err.contains("enum mismatch"), "got: {err}");

    let mut bad_brush = base.clone();
    bad_brush.root["components"]["schemas"]["DrawStrokeRequest"]["properties"]["size"]["maximum"] =
        json!(65);
    let err = verify_catalog_matches_openapi(&bad_brush).unwrap_err();
    assert!(err.contains("'maximum' mismatch"), "got: {err}");

    let mut bad_outline = base.clone();
    bad_outline.root["components"]["schemas"]["DrawTextRequest"]["properties"]["outline_width"]["maximum"] =
        json!(9);
    let err = verify_catalog_matches_openapi(&bad_outline).unwrap_err();
    assert!(err.contains("'maximum' mismatch"), "got: {err}");

    let mut bad_deps = base;
    bad_deps.root["components"]["schemas"]["SelectionPasteRequest"]
        .as_object_mut()
        .unwrap()
        .remove("dependentRequired");
    let err = verify_catalog_matches_openapi(&bad_deps).unwrap_err();
    assert!(err.contains("missing dependentRequired"), "got: {err}");
}

#[test]
fn catalogue_parity_catches_object_type_point_format_nullable_sibling_and_hex_pattern_drift() {
    let base = parse_openapi_spec(OPENAPI_YAML).unwrap();
    assert!(verify_catalog_matches_openapi(&base).is_ok());

    let mut bad_zoom = base.clone();
    bad_zoom.root["components"]["schemas"]["ViewZoomRequest"]["oneOf"][0]["properties"]
        .as_object_mut()
        .unwrap()
        .insert("animate".to_owned(), json!({"type": "boolean"}));
    let err = verify_catalog_matches_openapi(&bad_zoom).unwrap_err();
    assert!(
        err.contains("oneOf branch properties mismatch"),
        "got: {err}"
    );

    let mut bad_point_min = base.clone();
    bad_point_min.root["components"]["schemas"]["Point"]["properties"]["x"]["minimum"] = json!(0);
    let err = verify_catalog_matches_openapi(&bad_point_min).unwrap_err();
    assert!(err.contains("'minimum' mismatch"), "got: {err}");

    let mut bad_point_fmt = base.clone();
    bad_point_fmt.root["components"]["schemas"]["Point"]["properties"]["x"]
        .as_object_mut()
        .unwrap()
        .remove("format");
    let err = verify_catalog_matches_openapi(&bad_point_fmt).unwrap_err();
    assert!(err.contains("format int32"), "got: {err}");

    let mut bad_save = base.clone();
    bad_save.root["components"]["schemas"]["CanvasSaveRequest"]["properties"]["path"]["oneOf"][0]
        ["maxLength"] = json!(255);
    let err = verify_catalog_matches_openapi(&bad_save).unwrap_err();
    assert!(err.contains("'maxLength' mismatch"), "got: {err}");

    let mut bad_save_sibling = base.clone();
    bad_save_sibling.root["components"]["schemas"]["CanvasSaveRequest"]["properties"]["path"]["maxLength"] =
        json!(255);
    let err = verify_catalog_matches_openapi(&bad_save_sibling).unwrap_err();
    assert!(err.contains("'maxLength' mismatch"), "got: {err}");

    let mut bad_save_min_sibling = base.clone();
    bad_save_min_sibling.root["components"]["schemas"]["CanvasSaveRequest"]["properties"]["path"]
        ["minLength"] = json!(5);
    let err = verify_catalog_matches_openapi(&bad_save_min_sibling).unwrap_err();
    assert!(err.contains("'minLength' mismatch"), "got: {err}");

    let mut bad_zoom_outer = base.clone();
    bad_zoom_outer.root["components"]["schemas"]["ViewZoomRequest"]["required"] = json!(["factor"]);
    let err = verify_catalog_matches_openapi(&bad_zoom_outer).unwrap_err();
    assert!(err.contains("outer required"), "got: {err}");

    let mut bad_frac = base.clone();
    bad_frac.root["components"]["schemas"]["Rect"]["properties"]["width"]["maximum"] = json!(100.5);
    let err = verify_catalog_matches_openapi(&bad_frac).unwrap_err();
    assert!(err.contains("'maximum' mismatch"), "got: {err}");

    let mut bad_obj_type = base.clone();
    bad_obj_type.root["components"]["schemas"]["CanvasNewRequest"]
        .as_object_mut()
        .unwrap()
        .remove("type");
    let err = verify_catalog_matches_openapi(&bad_obj_type).unwrap_err();
    assert!(err.contains("expected type 'object'"), "got: {err}");

    let mut bad_branch_type = base.clone();
    bad_branch_type.root["components"]["schemas"]["ViewZoomRequest"]["oneOf"][0]
        .as_object_mut()
        .unwrap()
        .remove("type");
    let err = verify_catalog_matches_openapi(&bad_branch_type).unwrap_err();
    assert!(err.contains("expected type 'object'"), "got: {err}");

    let mut bad_hex = base.clone();
    bad_hex.root["components"]["schemas"]["RgbaHex"]["pattern"] = json!("^#.*$");
    let err = verify_catalog_matches_openapi(&bad_hex).unwrap_err();
    assert!(err.contains("hex color pattern mismatch"), "got: {err}");

    let mut bad_null_type = base.clone();
    bad_null_type.root["components"]["schemas"]["CanvasSaveRequest"]["properties"]["path"]["type"] =
        json!("string");
    assert!(verify_catalog_matches_openapi(&bad_null_type).is_err());

    let mut bad_scalar_fmt = base;
    bad_scalar_fmt.root["components"]["schemas"]["DrawFillRequest"]["properties"]["x"]
        .as_object_mut()
        .unwrap()
        .remove("format");
    let err = verify_catalog_matches_openapi(&bad_scalar_fmt).unwrap_err();
    assert!(err.contains("format int32"), "got: {err}");
}
