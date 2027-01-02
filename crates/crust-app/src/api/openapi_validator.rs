//! Std-only YAML parser and fail-closed `OpenAPI` 3.1 schema validator for contract parity tests.

use std::collections::BTreeMap;

use serde_json::{Map, Number, Value};

pub(super) const HEX_COLOR_PATTERN: &str = "^#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?$";
const MAX_REF_DEPTH: usize = 16;
const OPENAPI_HTTP_METHODS: &[&str] = &[
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];
const PATH_ITEM_METADATA_KEYS: &[&str] = &["summary", "description", "servers", "parameters"];

/// Parsed contract for a single `(METHOD, PATH)` operation from `openapi/crust-api.yaml`.
#[derive(Debug, Clone)]
pub(super) struct OperationContract {
    pub(super) request_schema: Option<Value>,
    pub(super) request_required: bool,
    pub(super) response_200_schema: Option<Value>,
    pub(super) response_200_content_type: Option<String>,
    pub(super) auth_required: bool,
}

/// Parsed `OpenAPI` specification derived directly from YAML.
#[derive(Debug, Clone)]
pub(super) struct OpenApiSpec {
    pub(super) root: Value,
    pub(super) operations: BTreeMap<(String, String), OperationContract>,
}

enum ValidationError {
    Schema(String),
    Value(String),
}

impl ValidationError {
    fn into_message(self) -> String {
        match self {
            Self::Schema(msg) | Self::Value(msg) => msg,
        }
    }
}

struct Line<'a> {
    indent: usize,
    text: &'a str,
}

struct YamlParser<'a> {
    lines: Vec<Line<'a>>,
    pos: usize,
}

/// Parses `yaml` into an [`OpenApiSpec`] with all `(METHOD, PATH)` operations derived from `paths`.
pub(super) fn parse_openapi_spec(yaml: &str) -> Result<OpenApiSpec, String> {
    let root = parse_yaml(yaml)?;
    let paths = root
        .get("paths")
        .and_then(Value::as_object)
        .ok_or_else(|| "OpenAPI spec missing object 'paths'".to_owned())?;
    let global_auth = parse_security_required(&root, root.get("security"), false, "top-level")?;

    let mut operations = BTreeMap::new();
    for (path, item) in paths {
        let item_obj = item
            .as_object()
            .ok_or_else(|| format!("path '{path}' must map to an object"))?;
        for (key, value) in item_obj {
            if OPENAPI_HTTP_METHODS.contains(&key.as_str()) {
                let op_obj = value
                    .as_object()
                    .ok_or_else(|| format!("{key} {path} must map to an object"))?;
                let ctx = format!("{key} {path}");
                let contract = extract_operation_contract(&root, op_obj, global_auth, &ctx)?;
                operations.insert((key.to_ascii_uppercase(), path.clone()), contract);
            } else if !PATH_ITEM_METADATA_KEYS.contains(&key.as_str()) && !key.starts_with("x-") {
                return Err(format!("unsupported Path Item key '{key}' under '{path}'"));
            }
        }
    }
    Ok(OpenApiSpec { root, operations })
}

fn verify_bearer_scheme(root: &Value, ctx: &str) -> Result<(), String> {
    let scheme = root
        .pointer("/components/securitySchemes/bearerAuth")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{ctx}: missing components.securitySchemes.bearerAuth"))?;
    let ty = scheme.get("type").and_then(Value::as_str);
    let name = scheme.get("scheme").and_then(Value::as_str);
    if ty != Some("http") || name != Some("bearer") {
        return Err(format!(
            "{ctx}: bearerAuth must define type=http and scheme=bearer (got type={ty:?}, scheme={name:?})"
        ));
    }
    Ok(())
}

fn parse_security_required(
    root: &Value,
    security: Option<&Value>,
    default: bool,
    ctx: &str,
) -> Result<bool, String> {
    let Some(node) = security else {
        return Ok(default);
    };
    let arr = node
        .as_array()
        .ok_or_else(|| format!("{ctx}: 'security' must be an array"))?;
    if arr.is_empty() {
        return Ok(false);
    }
    let mut allows_anonymous = false;
    for entry in arr {
        let obj = entry
            .as_object()
            .ok_or_else(|| format!("{ctx}: 'security' entries must be objects"))?;
        if obj.is_empty() {
            allows_anonymous = true;
            continue;
        }
        for (scheme, scopes) in obj {
            if scheme != "bearerAuth" {
                return Err(format!("{ctx}: unsupported security scheme '{scheme}'"));
            }
            verify_bearer_scheme(root, ctx)?;
            let scope_arr = scopes
                .as_array()
                .ok_or_else(|| format!("{ctx}: security scheme '{scheme}' must map to an array"))?;
            if !scope_arr.is_empty() {
                return Err(format!(
                    "{ctx}: unsupported non-empty scopes for '{scheme}'"
                ));
            }
        }
    }
    Ok(!allows_anonymous)
}

fn extract_operation_contract(
    root: &Value,
    op: &Map<String, Value>,
    global_auth: bool,
    ctx: &str,
) -> Result<OperationContract, String> {
    let req_body = op.get("requestBody").and_then(Value::as_object);
    let request_required = req_body
        .and_then(|b| b.get("required"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let request_schema = if let Some(content_node) = req_body.and_then(|b| b.get("content")) {
        let content = content_node
            .as_object()
            .ok_or_else(|| format!("{ctx}: requestBody.content must be an object"))?;
        for media_type in content.keys() {
            if media_type != "application/json" {
                return Err(format!(
                    "{ctx}: unsupported requestBody media type '{media_type}'"
                ));
            }
        }
        content
            .get("application/json")
            .and_then(|m| m.get("schema"))
            .cloned()
    } else {
        None
    };

    let (response_200_content_type, response_200_schema) = if let Some(content_node) = op
        .get("responses")
        .and_then(|r| r.get("200"))
        .and_then(|r| r.get("content"))
    {
        let content = content_node
            .as_object()
            .ok_or_else(|| format!("{ctx}: responses.200.content must be an object"))?;
        if content.len() > 1 {
            return Err(format!(
                "{ctx}: unsupported multiple 200 response media types ({})",
                content.len()
            ));
        }
        content.iter().next().map_or((None, None), |(ct, media)| {
            (Some(ct.clone()), media.get("schema").cloned())
        })
    } else {
        (None, None)
    };

    let auth_required = parse_security_required(root, op.get("security"), global_auth, ctx)?;

    Ok(OperationContract {
        request_schema,
        request_required,
        response_200_schema,
        response_200_content_type,
        auth_required,
    })
}

fn resolve_ref_once<'a>(root: &'a Value, reference: &str) -> Result<&'a Value, String> {
    let pointer = reference
        .strip_prefix('#')
        .filter(|p| p.starts_with('/'))
        .ok_or_else(|| format!("unsupported $ref: {reference}"))?;
    root.pointer(pointer)
        .ok_or_else(|| format!("broken $ref: {reference}"))
}

fn merge_schema_objects(target: &mut Map<String, Value>, siblings: &Map<String, Value>) {
    for (key, val) in siblings {
        if key == "$ref" {
            continue;
        }
        match key.as_str() {
            "minimum" => {
                if let (Some(prev), Some(next)) =
                    (target.get(key).and_then(Value::as_f64), val.as_f64())
                {
                    if next > prev {
                        target.insert(key.clone(), val.clone());
                    }
                    continue;
                }
            }
            "maximum" => {
                if let (Some(prev), Some(next)) =
                    (target.get(key).and_then(Value::as_f64), val.as_f64())
                {
                    if next < prev {
                        target.insert(key.clone(), val.clone());
                    }
                    continue;
                }
            }
            "minLength" | "minItems" => {
                if let (Some(prev), Some(next)) =
                    (target.get(key).and_then(Value::as_u64), val.as_u64())
                {
                    if next > prev {
                        target.insert(key.clone(), val.clone());
                    }
                    continue;
                }
            }
            "maxLength" | "maxItems" => {
                if let (Some(prev), Some(next)) =
                    (target.get(key).and_then(Value::as_u64), val.as_u64())
                {
                    if next < prev {
                        target.insert(key.clone(), val.clone());
                    }
                    continue;
                }
            }
            _ => {}
        }
        target.insert(key.clone(), val.clone());
    }
}

/// Dereferences local JSON pointer `$ref` chains inside `root`, merging `OpenAPI` 3.1 sibling keywords.
pub(super) fn resolve_schema(root: &Value, schema: &Value) -> Result<Value, String> {
    resolve_schema_depth(root, schema, 0)
}

fn resolve_schema_depth(root: &Value, schema: &Value, depth: usize) -> Result<Value, String> {
    if depth > MAX_REF_DEPTH {
        return Err("cyclic $ref chain exceeded depth limit".to_owned());
    }
    let obj = schema
        .as_object()
        .ok_or_else(|| "schema must be an object".to_owned())?;
    let Some(ref_node) = obj.get("$ref") else {
        return Ok(schema.clone());
    };
    let reference = ref_node
        .as_str()
        .ok_or_else(|| "$ref must be a string".to_owned())?;
    let target = resolve_ref_once(root, reference)?;
    let mut resolved = resolve_schema_depth(root, target, depth + 1)?;
    let resolved_obj = resolved
        .as_object_mut()
        .ok_or_else(|| format!("resolved $ref '{reference}' must be an object"))?;
    merge_schema_objects(resolved_obj, obj);
    Ok(resolved)
}

/// Validates `value` against an `OpenAPI` 3.1 / JSON Schema node rooted at `root`.
pub(super) fn validate_value(
    root: &Value,
    schema: &Value,
    value: &Value,
    path: &str,
) -> Result<(), String> {
    validate_inner(root, schema, value, path, 0).map_err(ValidationError::into_message)
}

fn validate_inner(
    root: &Value,
    schema: &Value,
    value: &Value,
    path: &str,
    depth: usize,
) -> Result<(), ValidationError> {
    if depth > MAX_REF_DEPTH {
        return Err(ValidationError::Schema(format!(
            "{path}: cyclic $ref chain exceeded depth limit"
        )));
    }
    let obj = schema
        .as_object()
        .ok_or_else(|| ValidationError::Schema(format!("{path}: schema must be an object")))?;
    check_known_keywords(obj, path)?;

    if let Some(ref_node) = obj.get("$ref") {
        let reference = ref_node
            .as_str()
            .ok_or_else(|| ValidationError::Schema(format!("{path}: $ref must be a string")))?;
        let target = resolve_ref_once(root, reference).map_err(ValidationError::Schema)?;
        validate_inner(root, target, value, path, depth + 1)?;
    }

    if let Some(branches_node) = obj.get("oneOf") {
        let branches = branches_node
            .as_array()
            .ok_or_else(|| ValidationError::Schema(format!("{path}: 'oneOf' must be an array")))?;
        let mut matches = 0_usize;
        for branch in branches {
            match validate_inner(root, branch, value, path, depth + 1) {
                Ok(()) => matches += 1,
                Err(ValidationError::Value(_)) => {}
                Err(err @ ValidationError::Schema(_)) => return Err(err),
            }
        }
        if matches != 1 {
            return Err(ValidationError::Value(format!(
                "{path}: expected exactly 1 oneOf branch to match, got {matches}"
            )));
        }
    }

    if let Some(type_node) = obj.get("type") {
        check_type(type_node, value, path)?;
    }
    if let Some(enum_node) = obj.get("enum") {
        let enum_vals = enum_node
            .as_array()
            .ok_or_else(|| ValidationError::Schema(format!("{path}: 'enum' must be an array")))?;
        if !enum_vals.iter().any(|candidate| candidate == value) {
            return Err(ValidationError::Value(format!(
                "{path}: value {value} not in enum {enum_vals:?}"
            )));
        }
    }

    validate_string(obj, value, path)?;
    validate_number(obj, value, path)?;
    validate_array(root, obj, value, path, depth)?;
    validate_object(root, obj, value, path, depth)?;
    Ok(())
}

fn check_known_keywords(obj: &Map<String, Value>, path: &str) -> Result<(), ValidationError> {
    for key in obj.keys() {
        let known = matches!(
            key.as_str(),
            "$ref"
                | "oneOf"
                | "type"
                | "enum"
                | "default"
                | "description"
                | "format"
                | "pattern"
                | "minLength"
                | "maxLength"
                | "minimum"
                | "maximum"
                | "items"
                | "minItems"
                | "maxItems"
                | "required"
                | "dependentRequired"
                | "properties"
                | "additionalProperties"
        );
        if !known {
            return Err(ValidationError::Schema(format!(
                "{path}: unsupported schema keyword '{key}'"
            )));
        }
    }
    Ok(())
}

fn opt_f64(
    obj: &Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<Option<f64>, ValidationError> {
    obj.get(key).map_or(Ok(None), |val| {
        val.as_f64()
            .ok_or_else(|| ValidationError::Schema(format!("{path}: '{key}' must be a number")))
            .map(Some)
    })
}

fn opt_u64(
    obj: &Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<Option<u64>, ValidationError> {
    obj.get(key).map_or(Ok(None), |val| {
        val.as_u64()
            .ok_or_else(|| {
                ValidationError::Schema(format!("{path}: '{key}' must be a non-negative integer"))
            })
            .map(Some)
    })
}

fn opt_str<'a>(
    obj: &'a Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<Option<&'a str>, ValidationError> {
    obj.get(key).map_or(Ok(None), |val| {
        val.as_str()
            .ok_or_else(|| ValidationError::Schema(format!("{path}: '{key}' must be a string")))
            .map(Some)
    })
}

fn value_matches_type(type_name: &str, value: &Value) -> bool {
    match type_name {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
        "number" => value.is_number(),
        _ => false,
    }
}

fn check_type(type_node: &Value, value: &Value, path: &str) -> Result<(), ValidationError> {
    let matched = match type_node {
        Value::String(name) => value_matches_type(name, value),
        Value::Array(names) => {
            let mut found = false;
            for item in names {
                let name = item.as_str().ok_or_else(|| {
                    ValidationError::Schema(format!("{path}: 'type' entries must be strings"))
                })?;
                if value_matches_type(name, value) {
                    found = true;
                }
            }
            found
        }
        _ => {
            return Err(ValidationError::Schema(format!(
                "{path}: invalid 'type' keyword {type_node}"
            )));
        }
    };
    if !matched {
        return Err(ValidationError::Value(format!(
            "{path}: value {value} does not match type {type_node}"
        )));
    }
    Ok(())
}

fn is_hex_color(text: &str) -> bool {
    let Some(hex) = text.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_valid_http_uri(text: &str) -> bool {
    if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = text
        .strip_prefix("http://")
        .or_else(|| text.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = if let Some((h, port)) = authority.split_once(':') {
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        h
    } else {
        authority
    };
    !host.is_empty()
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.contains("..")
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
}

fn validate_string(
    obj: &Map<String, Value>,
    value: &Value,
    path: &str,
) -> Result<(), ValidationError> {
    let min = opt_u64(obj, "minLength", path)?;
    let max = opt_u64(obj, "maxLength", path)?;
    let pattern = opt_str(obj, "pattern", path)?;
    let format = opt_str(obj, "format", path)?;
    let Some(text) = value.as_str() else {
        return Ok(());
    };
    let len = text.chars().count() as u64;
    if let Some(min_len) = min
        && len < min_len
    {
        return Err(ValidationError::Value(format!(
            "{path}: string length {len} < minLength {min_len}"
        )));
    }
    if let Some(max_len) = max
        && len > max_len
    {
        return Err(ValidationError::Value(format!(
            "{path}: string length {len} > maxLength {max_len}"
        )));
    }
    if let Some(pat) = pattern {
        if pat != HEX_COLOR_PATTERN {
            return Err(ValidationError::Schema(format!(
                "{path}: unsupported pattern '{pat}'"
            )));
        }
        if !is_hex_color(text) {
            return Err(ValidationError::Value(format!(
                "{path}: '{text}' does not match {pat}"
            )));
        }
    }
    if let Some(fmt) = format {
        match fmt {
            "uri" => {
                if !is_valid_http_uri(text) {
                    return Err(ValidationError::Value(format!(
                        "{path}: '{text}' is not a valid http(s) URI"
                    )));
                }
            }
            "binary" => {}
            other => {
                return Err(ValidationError::Schema(format!(
                    "{path}: unsupported string format '{other}'"
                )));
            }
        }
    }
    Ok(())
}

fn validate_number(
    obj: &Map<String, Value>,
    value: &Value,
    path: &str,
) -> Result<(), ValidationError> {
    let min = opt_f64(obj, "minimum", path)?;
    let max = opt_f64(obj, "maximum", path)?;
    let format = opt_str(obj, "format", path)?;
    let Some(num) = value.as_f64() else {
        return Ok(());
    };
    if let Some(min_val) = min
        && num < min_val
    {
        return Err(ValidationError::Value(format!(
            "{path}: number {num} < minimum {min_val}"
        )));
    }
    if let Some(max_val) = max
        && num > max_val
    {
        return Err(ValidationError::Value(format!(
            "{path}: number {num} > maximum {max_val}"
        )));
    }
    if let Some(fmt) = format {
        match fmt {
            "int32" => {
                let Some(int_val) = value.as_i64() else {
                    return Err(ValidationError::Value(format!(
                        "{path}: expected integer for format int32"
                    )));
                };
                if i32::try_from(int_val).is_err() {
                    return Err(ValidationError::Value(format!(
                        "{path}: integer {int_val} outside int32 bounds"
                    )));
                }
            }
            other => {
                return Err(ValidationError::Schema(format!(
                    "{path}: unsupported numeric format '{other}'"
                )));
            }
        }
    }
    Ok(())
}

fn validate_array(
    root: &Value,
    obj: &Map<String, Value>,
    value: &Value,
    path: &str,
    depth: usize,
) -> Result<(), ValidationError> {
    let min = opt_u64(obj, "minItems", path)?;
    let max = opt_u64(obj, "maxItems", path)?;
    let Some(items) = value.as_array() else {
        return Ok(());
    };
    let len = items.len() as u64;
    if let Some(min_items) = min
        && len < min_items
    {
        return Err(ValidationError::Value(format!(
            "{path}: array length {len} < minItems {min_items}"
        )));
    }
    if let Some(max_items) = max
        && len > max_items
    {
        return Err(ValidationError::Value(format!(
            "{path}: array length {len} > maxItems {max_items}"
        )));
    }
    if let Some(item_schema) = obj.get("items") {
        for (idx, item) in items.iter().enumerate() {
            validate_inner(root, item_schema, item, &format!("{path}[{idx}]"), depth)?;
        }
    }
    Ok(())
}

fn validate_object(
    root: &Value,
    obj: &Map<String, Value>,
    value: &Value,
    path: &str,
    depth: usize,
) -> Result<(), ValidationError> {
    let required = obj.get("required").map_or(Ok(None), |node| {
        let arr = node.as_array().ok_or_else(|| {
            ValidationError::Schema(format!("{path}: 'required' must be an array"))
        })?;
        let mut fields = Vec::with_capacity(arr.len());
        for entry in arr {
            let name = entry.as_str().ok_or_else(|| {
                ValidationError::Schema(format!("{path}: 'required' entries must be strings"))
            })?;
            fields.push(name);
        }
        Ok(Some(fields))
    })?;
    let props = obj.get("properties").map_or(Ok(None), |node| {
        node.as_object()
            .ok_or_else(|| {
                ValidationError::Schema(format!("{path}: 'properties' must be an object"))
            })
            .map(Some)
    })?;
    let reject_extra = obj.get("additionalProperties").map_or(Ok(false), |node| {
        node.as_bool().map(|allow| !allow).ok_or_else(|| {
            ValidationError::Schema(format!("{path}: 'additionalProperties' must be a boolean"))
        })
    })?;

    let Some(map) = value.as_object() else {
        return Ok(());
    };
    if let Some(fields) = required {
        for field in fields {
            if !map.contains_key(field) {
                return Err(ValidationError::Value(format!(
                    "{path}: missing required field '{field}'"
                )));
            }
        }
    }
    check_dependent_required(obj, map, path)?;
    for (key, val) in map {
        if let Some(prop_schema) = props.and_then(|p| p.get(key)) {
            validate_inner(root, prop_schema, val, &format!("{path}.{key}"), depth)?;
        } else if reject_extra {
            return Err(ValidationError::Value(format!(
                "{path}: unexpected field '{key}'"
            )));
        }
    }
    Ok(())
}

fn check_dependent_required(
    obj: &Map<String, Value>,
    map: &Map<String, Value>,
    path: &str,
) -> Result<(), ValidationError> {
    let Some(dep_node) = obj.get("dependentRequired") else {
        return Ok(());
    };
    let deps_obj = dep_node.as_object().ok_or_else(|| {
        ValidationError::Schema(format!("{path}: 'dependentRequired' must be an object"))
    })?;
    for (trigger, reqs_node) in deps_obj {
        let reqs = reqs_node.as_array().ok_or_else(|| {
            ValidationError::Schema(format!(
                "{path}: dependentRequired.{trigger} must be an array"
            ))
        })?;
        for req in reqs {
            let name = req.as_str().ok_or_else(|| {
                ValidationError::Schema(format!(
                    "{path}: dependentRequired.{trigger} entries must be strings"
                ))
            })?;
            if map.contains_key(trigger) && !map.contains_key(name) {
                return Err(ValidationError::Value(format!(
                    "{path}: field '{trigger}' requires '{name}'"
                )));
            }
        }
    }
    Ok(())
}

fn parse_yaml(yaml: &str) -> Result<Value, String> {
    let mut lines = Vec::new();
    for raw in yaml.lines() {
        let trimmed = raw.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        lines.push(Line {
            indent: raw.len() - trimmed.len(),
            text: strip_inline_comment(trimmed),
        });
    }
    let mut parser = YamlParser { lines, pos: 0 };
    if parser.lines.is_empty() {
        return Ok(Value::Null);
    }
    let indent = parser.peek().map_or(0, |l| l.indent);
    let root = parser.parse_node(indent)?;
    if let Some(leftover) = parser.peek() {
        return Err(format!(
            "unparsed trailing YAML at indent {}: '{}'",
            leftover.indent, leftover.text
        ));
    }
    Ok(root)
}

fn can_start_quote(prev: char) -> bool {
    prev.is_whitespace() || matches!(prev, ':' | '[' | ',')
}

fn strip_inline_comment(text: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut prev = ' ';
    for (idx, ch) in text.char_indices() {
        match ch {
            '\'' if in_single => in_single = false,
            '\'' if !in_double && can_start_quote(prev) => in_single = true,
            '"' if in_double && prev != '\\' => in_double = false,
            '"' if !in_single && can_start_quote(prev) => in_double = true,
            '#' if !in_single && !in_double && prev.is_whitespace() => {
                return text.get(..idx).unwrap_or(text).trim_end();
            }
            _ => {}
        }
        prev = ch;
    }
    text.trim_end()
}

fn split_yaml_mapping(text: &str) -> Option<(&str, &str)> {
    let mut in_single = false;
    let mut in_double = false;
    let mut prev = ' ';
    let bytes = text.as_bytes();
    for (idx, ch) in text.char_indices() {
        match ch {
            '\'' if in_single => in_single = false,
            '\'' if !in_double && can_start_quote(prev) => in_single = true,
            '"' if in_double && prev != '\\' => in_double = false,
            '"' if !in_single && can_start_quote(prev) => in_double = true,
            ':' if !in_single && !in_double => {
                let next = bytes.get(idx + 1).copied();
                if next.is_none_or(|b| b.is_ascii_whitespace()) {
                    let key = text.get(..idx)?.trim();
                    let val = text.get(idx + 1..)?.trim();
                    return Some((unquote_scalar(key), val));
                }
            }
            _ => {}
        }
        prev = ch;
    }
    None
}

fn unquote_scalar(text: &str) -> &str {
    if let Some(inner) = text.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return inner;
    }
    if let Some(inner) = text.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return inner;
    }
    text
}

fn parse_yaml_int(raw: &str) -> Option<i64> {
    if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16).ok();
    }
    if let Some(oct) = raw.strip_prefix("0o").or_else(|| raw.strip_prefix("0O")) {
        return i64::from_str_radix(oct, 8).ok();
    }
    raw.parse::<i64>().ok()
}

fn parse_scalar(raw: &str) -> Value {
    if let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Value::String(inner.replace("\\\"", "\"").replace("\\\\", "\\"));
    }
    if let Some(inner) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return Value::String(inner.replace("''", "'"));
    }
    if raw == "{}" {
        return Value::Object(Map::new());
    }
    if raw.starts_with('[') && raw.ends_with(']') {
        return parse_flow_seq(raw);
    }
    match raw {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "null" | "~" | "" => Value::Null,
        _ => parse_yaml_int(raw).map_or_else(
            || {
                raw.parse::<f64>()
                    .ok()
                    .and_then(Number::from_f64)
                    .map_or_else(|| Value::String(raw.to_owned()), Value::Number)
            },
            |i| Value::Number(i.into()),
        ),
    }
}

fn parse_flow_seq(raw: &str) -> Value {
    let inner = raw
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or("")
        .trim();
    if inner.is_empty() {
        return Value::Array(Vec::new());
    }
    let mut parts = Vec::new();
    let mut start = 0_usize;
    let mut in_single = false;
    let mut in_double = false;
    let mut prev = ' ';
    for (idx, ch) in inner.char_indices() {
        match ch {
            '\'' if in_single => in_single = false,
            '\'' if !in_double && can_start_quote(prev) => in_single = true,
            '"' if in_double && prev != '\\' => in_double = false,
            '"' if !in_single && can_start_quote(prev) => in_double = true,
            ',' if !in_single && !in_double => {
                if let Some(slice) = inner.get(start..idx) {
                    parts.push(parse_scalar(slice.trim()));
                }
                start = idx + 1;
            }
            _ => {}
        }
        prev = ch;
    }
    if let Some(slice) = inner.get(start..) {
        parts.push(parse_scalar(slice.trim()));
    }
    Value::Array(parts)
}

impl<'a> YamlParser<'a> {
    fn peek(&self) -> Option<&Line<'a>> {
        self.lines.get(self.pos)
    }

    fn next_line(&mut self) -> Option<Line<'a>> {
        let line = self.lines.get(self.pos)?;
        self.pos += 1;
        Some(Line {
            indent: line.indent,
            text: line.text,
        })
    }

    fn parse_node(&mut self, min_indent: usize) -> Result<Value, String> {
        let Some(first) = self.peek() else {
            return Ok(Value::Null);
        };
        if first.indent < min_indent {
            return Ok(Value::Null);
        }
        if first.text == "-" || first.text.starts_with("- ") {
            self.parse_sequence(first.indent)
        } else if split_yaml_mapping(first.text).is_some() {
            self.parse_mapping(first.indent)
        } else {
            let line = self
                .next_line()
                .ok_or_else(|| "unexpected EOF".to_owned())?;
            Ok(parse_scalar(line.text))
        }
    }

    fn parse_block_scalar(&mut self, parent_indent: usize, joiner: &str) -> String {
        let mut parts = Vec::new();
        while let Some(next) = self.peek() {
            if next.indent <= parent_indent {
                break;
            }
            if let Some(line) = self.next_line() {
                parts.push(line.text);
            }
        }
        parts.join(joiner)
    }

    fn parse_mapping_value(&mut self, val_text: &str, indent: usize) -> Result<Value, String> {
        match val_text {
            ">" | ">-" => Ok(Value::String(self.parse_block_scalar(indent, " "))),
            "|" | "|-" => Ok(Value::String(self.parse_block_scalar(indent, "\n"))),
            other if other.starts_with('|') || other.starts_with('>') => {
                Err(format!("unsupported YAML block scalar indicator '{other}'"))
            }
            "" => {
                if self.peek().is_some_and(|n| n.indent > indent) {
                    self.parse_node(indent + 1)
                } else {
                    Ok(Value::Null)
                }
            }
            scalar => Ok(parse_scalar(scalar)),
        }
    }

    fn parse_mapping(&mut self, indent: usize) -> Result<Value, String> {
        let mut map = Map::new();
        while let Some(line) = self.peek() {
            if line.indent != indent || line.text == "-" || line.text.starts_with("- ") {
                break;
            }
            let current = self
                .next_line()
                .ok_or_else(|| "unexpected EOF".to_owned())?;
            let (key, val_text) = split_yaml_mapping(current.text)
                .ok_or_else(|| format!("expected mapping entry, got '{}'", current.text))?;
            let value = self.parse_mapping_value(val_text, indent)?;
            if map.insert(key.to_owned(), value).is_some() {
                return Err(format!("duplicate YAML mapping key '{key}'"));
            }
        }
        Ok(Value::Object(map))
    }

    fn parse_sequence(&mut self, indent: usize) -> Result<Value, String> {
        let mut items = Vec::new();
        while let Some(line) = self.peek() {
            if line.indent != indent || (line.text != "-" && !line.text.starts_with("- ")) {
                break;
            }
            let current = self
                .next_line()
                .ok_or_else(|| "unexpected EOF".to_owned())?;
            let rest = current.text.strip_prefix('-').unwrap_or("").trim();
            if rest.is_empty() {
                items.push(self.parse_node(indent + 1)?);
            } else if let Some((k, v)) = split_yaml_mapping(rest) {
                let mut map = Map::new();
                let first_val = self.parse_mapping_value(v, indent)?;
                map.insert(k.to_owned(), first_val);
                if let Some(next) = self.peek()
                    && next.indent > indent
                    && let Value::Object(extra) = self.parse_mapping(next.indent)?
                {
                    for (ek, ev) in extra {
                        if map.insert(ek.clone(), ev).is_some() {
                            return Err(format!("duplicate YAML mapping key '{ek}'"));
                        }
                    }
                }
                items.push(Value::Object(map));
            } else {
                items.push(parse_scalar(rest));
            }
        }
        Ok(Value::Array(items))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{parse_openapi_spec, parse_yaml, resolve_schema, validate_value};

    #[test]
    fn validator_rejects_unknown_missing_enum_range_hex_and_broken_ref() {
        let root = json!({
            "components": {
                "schemas": {
                    "Item": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["kind", "count", "color"],
                        "properties": {
                            "kind": { "type": "string", "enum": ["a", "b"] },
                            "count": { "type": "integer", "minimum": 1, "maximum": 4 },
                            "color": { "type": "string", "pattern": "^#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?$" }
                        }
                    }
                }
            }
        });
        let schema = json!({ "$ref": "#/components/schemas/Item" });
        let ok = json!({"kind": "a", "count": 2, "color": "#112233FF"});
        assert!(validate_value(&root, &schema, &ok, "$").is_ok());
        assert!(
            validate_value(
                &root,
                &schema,
                &json!({"kind": "a", "count": 2, "color": "#112233", "extra": 1}),
                "$"
            )
            .is_err()
        );
        assert!(validate_value(&root, &schema, &json!({"kind": "a", "count": 2}), "$").is_err());
        assert!(
            validate_value(
                &root,
                &schema,
                &json!({"kind": "c", "count": 2, "color": "#112233"}),
                "$"
            )
            .is_err()
        );
        assert!(
            validate_value(
                &root,
                &schema,
                &json!({"kind": "a", "count": 5, "color": "#112233"}),
                "$"
            )
            .is_err()
        );
        assert!(
            validate_value(
                &root,
                &schema,
                &json!({"kind": "a", "count": 2, "color": "red"}),
                "$"
            )
            .is_err()
        );
        assert!(resolve_schema(&root, &json!({"$ref": "#/components/schemas/Missing"})).is_err());
        assert!(parse_openapi_spec("openapi: 3.1.0\n").is_err());
    }

    #[test]
    fn yaml_parser_enforces_full_consumption_block_scalars_quotes_and_hex() {
        assert!(parse_yaml("a: 1\n  b: 2\n c: 3\n").is_err());
        assert!(parse_yaml("desc: |+\n  line\n").is_err());

        let doc = parse_yaml(
            "desc: |\n  line one\n  line two\nitems: [\"a,b\", 'c']\nnote: Don't break # comment\nhex: 0x10\noct: 0o10\nafter: true\n",
        )
        .unwrap();
        assert_eq!(doc["desc"], json!("line one\nline two"));
        assert_eq!(doc["items"], json!(["a,b", "c"]));
        assert_eq!(doc["note"], json!("Don't break"));
        assert_eq!(doc["hex"], json!(16));
        assert_eq!(doc["oct"], json!(8));
        assert_eq!(doc["after"], json!(true));
    }

    #[test]
    fn validator_enforces_ref_siblings_oneof_schema_errors_and_pointer_escapes() {
        let root = json!({
            "components": {
                "schemas": {
                    "Dim": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "a/b~c": { "type": "string" },
                    "Union": {
                        "oneOf": [
                            { "type": "string" },
                            { "$ref": "#/components/schemas/Missing" }
                        ]
                    }
                }
            }
        });
        let sibling = json!({ "$ref": "#/components/schemas/Dim", "minimum": 13 });
        assert!(validate_value(&root, &sibling, &json!(12), "$").is_err());
        assert!(validate_value(&root, &sibling, &json!(13), "$").is_ok());
        let resolved = resolve_schema(&root, &sibling).unwrap();
        assert_eq!(resolved["minimum"], json!(13));
        assert_eq!(resolved["maximum"], json!(100));

        assert!(
            validate_value(
                &root,
                &json!({"$ref": "#/components/schemas/a~1b~0c"}),
                &json!("ok"),
                "$"
            )
            .is_ok()
        );
        assert!(
            resolve_schema(
                &root,
                &json!({"$ref": "#/components/schemas/Union/oneOf/0"})
            )
            .is_ok()
        );
        assert!(
            validate_value(
                &root,
                &json!({"$ref": "#/components/schemas/Union"}),
                &json!("hello"),
                "$"
            )
            .is_err()
        );
        assert!(
            validate_value(
                &root,
                &json!({"type": "integer", "minimum": "bad"}),
                &json!(5),
                "$"
            )
            .is_err()
        );
    }

    #[test]
    fn spec_parser_handles_security_alternatives_and_path_item_metadata() {
        let yaml = r#"
openapi: 3.1.0
components:
  securitySchemes:
    bearerAuth:
      type: http
      scheme: bearer
security:
  - bearerAuth: []
paths:
  /v1/health:
    summary: Health check item
    get:
      security:
        - {}
        - bearerAuth: []
      responses:
        "200":
          content:
            application/json:
              schema:
                type: object
"#;
        let spec = parse_openapi_spec(yaml).unwrap();
        assert_eq!(spec.operations.len(), 1);
        assert!(!spec.operations[&("GET".to_owned(), "/v1/health".to_owned())].auth_required);

        assert!(parse_openapi_spec(&yaml.replace("bearerAuth: []", "apiKey: []")).is_err());
        assert!(parse_openapi_spec(&yaml.replace("scheme: bearer", "scheme: basic")).is_err());
        assert!(
            parse_openapi_spec(
                &yaml.replace("summary: Health check item", "$ref: '#/paths/~1v1~1health'")
            )
            .is_err()
        );
        let multi_resp = yaml.replace(
            "schema:\n                type: object",
            "schema:\n                type: object\n            text/plain:\n              schema:\n                type: string",
        );
        assert!(parse_openapi_spec(&multi_resp).is_err());
        let bad_req = yaml.replace(
            "responses:",
            "requestBody:\n        content:\n          text/plain:\n            schema:\n              type: string\n      responses:",
        );
        assert!(parse_openapi_spec(&bad_req).is_err());
    }

    #[test]
    fn validator_checks_duplicate_keys_dependent_required_and_uri_syntax() {
        assert!(parse_yaml("minimum: 2\nminimum: 1\n").is_err());
        assert!(parse_yaml("items:\n  - name: a\n    name: b\n").is_err());

        let root = json!({
            "type": "object",
            "dependentRequired": { "width": ["height"], "height": ["width"] },
            "properties": {
                "width": { "type": "integer" },
                "height": { "type": "integer" },
                "url": { "type": "string", "format": "uri" }
            }
        });
        assert!(validate_value(&root, &root, &json!({}), "$").is_ok());
        assert!(validate_value(&root, &root, &json!({"width": 4, "height": 4}), "$").is_ok());
        assert!(validate_value(&root, &root, &json!({"width": 4}), "$").is_err());
        assert!(validate_value(&root, &root, &json!({"url": "https://not a host"}), "$").is_err());
        assert!(validate_value(&root, &root, &json!({"url": "https://"}), "$").is_err());
        assert!(validate_value(&root, &root, &json!({"url": "http://a"}), "$").is_ok());
        assert!(
            validate_value(
                &root,
                &root,
                &json!({"url": "https://github.com/LesserLasagna/Crust/releases/latest"}),
                "$"
            )
            .is_ok()
        );
    }
}
