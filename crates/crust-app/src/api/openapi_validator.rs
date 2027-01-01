//! Std-only YAML parser and fail-closed `OpenAPI` 3.1 schema validator for contract parity tests.

use std::collections::BTreeMap;

use serde_json::{Map, Number, Value};

const HEX_COLOR_PATTERN: &str = "^#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?$";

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
    let global_auth = root
        .get("security")
        .and_then(Value::as_array)
        .is_some_and(|arr| !arr.is_empty());

    let mut operations = BTreeMap::new();
    for (path, item) in paths {
        let item_obj = item
            .as_object()
            .ok_or_else(|| format!("path '{path}' must map to an object"))?;
        for (method, op) in item_obj {
            let op_obj = op
                .as_object()
                .ok_or_else(|| format!("{method} {path} must map to an object"))?;
            let contract = extract_operation_contract(op_obj, global_auth);
            operations.insert((method.to_ascii_uppercase(), path.clone()), contract);
        }
    }
    Ok(OpenApiSpec { root, operations })
}

fn extract_operation_contract(op: &Map<String, Value>, global_auth: bool) -> OperationContract {
    let req_body = op.get("requestBody").and_then(Value::as_object);
    let request_required = req_body
        .and_then(|b| b.get("required"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let request_schema = req_body
        .and_then(|b| b.get("content"))
        .and_then(|c| c.get("application/json"))
        .and_then(|m| m.get("schema"))
        .cloned();

    let resp_content = op
        .get("responses")
        .and_then(|r| r.get("200"))
        .and_then(|r| r.get("content"))
        .and_then(Value::as_object);
    let (response_200_content_type, response_200_schema) = resp_content
        .and_then(|c| c.iter().next())
        .map_or((None, None), |(ct, media)| {
            (Some(ct.clone()), media.get("schema").cloned())
        });

    let auth_required = op
        .get("security")
        .and_then(Value::as_array)
        .map_or(global_auth, |arr| !arr.is_empty());

    OperationContract {
        request_schema,
        request_required,
        response_200_schema,
        response_200_content_type,
        auth_required,
    }
}

/// Dereferences a JSON pointer `$ref` inside `root` (`#/components/schemas/...`).
pub(super) fn resolve_schema<'a>(root: &'a Value, schema: &'a Value) -> Result<&'a Value, String> {
    let mut current = schema;
    for _ in 0..16 {
        let Some(reference) = current.get("$ref").and_then(Value::as_str) else {
            return Ok(current);
        };
        let pointer = reference
            .strip_prefix("#/")
            .ok_or_else(|| format!("unsupported $ref: {reference}"))?;
        let mut cursor = root;
        for segment in pointer.split('/') {
            let decoded = segment.replace("~1", "/").replace("~0", "~");
            cursor = cursor
                .get(&decoded)
                .ok_or_else(|| format!("broken $ref: {reference}"))?;
        }
        current = cursor;
    }
    Err("cyclic $ref chain exceeded depth limit".to_owned())
}

/// Validates `value` against an `OpenAPI` 3.1 / JSON Schema node rooted at `root`.
pub(super) fn validate_value(
    root: &Value,
    schema: &Value,
    value: &Value,
    path: &str,
) -> Result<(), String> {
    let resolved = resolve_schema(root, schema)?;
    let obj = resolved
        .as_object()
        .ok_or_else(|| format!("{path}: schema must be an object"))?;
    check_known_keywords(obj, path)?;

    if let Some(branches) = obj.get("oneOf").and_then(Value::as_array) {
        let matches = branches
            .iter()
            .filter(|branch| validate_value(root, branch, value, path).is_ok())
            .count();
        if matches != 1 {
            return Err(format!(
                "{path}: expected exactly 1 oneOf branch to match, got {matches}"
            ));
        }
    }

    if let Some(type_node) = obj.get("type") {
        check_type(type_node, value, path)?;
    }
    if let Some(enum_vals) = obj.get("enum").and_then(Value::as_array)
        && !enum_vals.iter().any(|candidate| candidate == value)
    {
        return Err(format!("{path}: value {value} not in enum {enum_vals:?}"));
    }

    validate_string(obj, value, path)?;
    validate_number(obj, value, path)?;
    validate_array(root, obj, value, path)?;
    validate_object(root, obj, value, path)?;
    Ok(())
}

fn check_known_keywords(obj: &Map<String, Value>, path: &str) -> Result<(), String> {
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
                | "properties"
                | "additionalProperties"
        );
        if !known {
            return Err(format!("{path}: unsupported schema keyword '{key}'"));
        }
    }
    Ok(())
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

fn check_type(type_node: &Value, value: &Value, path: &str) -> Result<(), String> {
    let matched = match type_node {
        Value::String(name) => value_matches_type(name, value),
        Value::Array(names) => names
            .iter()
            .filter_map(Value::as_str)
            .any(|name| value_matches_type(name, value)),
        _ => return Err(format!("{path}: invalid 'type' keyword {type_node}")),
    };
    if !matched {
        return Err(format!(
            "{path}: value {value} does not match type {type_node}"
        ));
    }
    Ok(())
}

fn is_hex_color(text: &str) -> bool {
    let Some(hex) = text.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn validate_string(obj: &Map<String, Value>, value: &Value, path: &str) -> Result<(), String> {
    let Some(text) = value.as_str() else {
        return Ok(());
    };
    let len = text.chars().count();
    if let Some(min) = obj.get("minLength").and_then(Value::as_u64)
        && (len as u64) < min
    {
        return Err(format!("{path}: string length {len} < minLength {min}"));
    }
    if let Some(max) = obj.get("maxLength").and_then(Value::as_u64)
        && (len as u64) > max
    {
        return Err(format!("{path}: string length {len} > maxLength {max}"));
    }
    if let Some(pattern) = obj.get("pattern").and_then(Value::as_str) {
        if pattern != HEX_COLOR_PATTERN {
            return Err(format!("{path}: unsupported pattern '{pattern}'"));
        }
        if !is_hex_color(text) {
            return Err(format!("{path}: '{text}' does not match {pattern}"));
        }
    }
    if let Some(format) = obj.get("format").and_then(Value::as_str) {
        match format {
            "uri" => {
                let valid = text.starts_with("http://") || text.starts_with("https://");
                if !valid || text.len() <= 8 {
                    return Err(format!("{path}: '{text}' is not a valid http(s) URI"));
                }
            }
            "binary" => {}
            other => return Err(format!("{path}: unsupported string format '{other}'")),
        }
    }
    Ok(())
}

fn validate_number(obj: &Map<String, Value>, value: &Value, path: &str) -> Result<(), String> {
    let Some(num) = value.as_f64() else {
        return Ok(());
    };
    if let Some(min) = obj.get("minimum").and_then(Value::as_f64)
        && num < min
    {
        return Err(format!("{path}: number {num} < minimum {min}"));
    }
    if let Some(max) = obj.get("maximum").and_then(Value::as_f64)
        && num > max
    {
        return Err(format!("{path}: number {num} > maximum {max}"));
    }
    if let Some(format) = obj.get("format").and_then(Value::as_str) {
        match format {
            "int32" => {
                let Some(int_val) = value.as_i64() else {
                    return Err(format!("{path}: expected integer for format int32"));
                };
                if i32::try_from(int_val).is_err() {
                    return Err(format!("{path}: integer {int_val} outside int32 bounds"));
                }
            }
            other => return Err(format!("{path}: unsupported numeric format '{other}'")),
        }
    }
    Ok(())
}

fn validate_array(
    root: &Value,
    obj: &Map<String, Value>,
    value: &Value,
    path: &str,
) -> Result<(), String> {
    let Some(items) = value.as_array() else {
        return Ok(());
    };
    let len = items.len() as u64;
    if let Some(min) = obj.get("minItems").and_then(Value::as_u64)
        && len < min
    {
        return Err(format!("{path}: array length {len} < minItems {min}"));
    }
    if let Some(max) = obj.get("maxItems").and_then(Value::as_u64)
        && len > max
    {
        return Err(format!("{path}: array length {len} > maxItems {max}"));
    }
    if let Some(item_schema) = obj.get("items") {
        for (idx, item) in items.iter().enumerate() {
            validate_value(root, item_schema, item, &format!("{path}[{idx}]"))?;
        }
    }
    Ok(())
}

fn validate_object(
    root: &Value,
    obj: &Map<String, Value>,
    value: &Value,
    path: &str,
) -> Result<(), String> {
    let Some(map) = value.as_object() else {
        return Ok(());
    };
    if let Some(required) = obj.get("required").and_then(Value::as_array) {
        for field in required.iter().filter_map(Value::as_str) {
            if !map.contains_key(field) {
                return Err(format!("{path}: missing required field '{field}'"));
            }
        }
    }
    let props = obj.get("properties").and_then(Value::as_object);
    let reject_extra = obj.get("additionalProperties").and_then(Value::as_bool) == Some(false);
    for (key, val) in map {
        if let Some(prop_schema) = props.and_then(|p| p.get(key)) {
            validate_value(root, prop_schema, val, &format!("{path}.{key}"))?;
        } else if reject_extra {
            return Err(format!("{path}: unexpected field '{key}'"));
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
    parser.parse_node(indent)
}

fn strip_inline_comment(text: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut prev = ' ';
    for (idx, ch) in text.char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single && prev != '\\' => in_double = !in_double,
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
    let bytes = text.as_bytes();
    for (idx, ch) in text.char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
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

fn parse_scalar(raw: &str) -> Value {
    if let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Value::String(inner.replace("\\\"", "\"").replace("\\\\", "\\"));
    }
    if let Some(inner) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return Value::String(inner.replace("''", "'"));
    }
    if raw.starts_with('[') && raw.ends_with(']') {
        return parse_flow_seq(raw);
    }
    match raw {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "null" | "~" | "" => Value::Null,
        _ => raw.parse::<i64>().map_or_else(
            |_| {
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
    Value::Array(
        inner
            .split(',')
            .map(|part| parse_scalar(part.trim()))
            .collect(),
    )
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

    fn parse_folded_scalar(&mut self, parent_indent: usize) -> String {
        let mut parts = Vec::new();
        while let Some(next) = self.peek() {
            if next.indent <= parent_indent {
                break;
            }
            if let Some(line) = self.next_line() {
                parts.push(line.text);
            }
        }
        parts.join(" ")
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
            let value = if val_text == ">-" || val_text == ">" {
                Value::String(self.parse_folded_scalar(indent))
            } else if val_text.is_empty() {
                if self.peek().is_some_and(|n| n.indent > indent) {
                    self.parse_node(indent + 1)?
                } else {
                    Value::Null
                }
            } else {
                parse_scalar(val_text)
            };
            map.insert(key.to_owned(), value);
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
                let first_val = if v.is_empty() {
                    if self.peek().is_some_and(|n| n.indent > indent) {
                        self.parse_node(indent + 1)?
                    } else {
                        Value::Null
                    }
                } else {
                    parse_scalar(v)
                };
                map.insert(k.to_owned(), first_val);
                if let Some(next) = self.peek()
                    && next.indent > indent
                    && let Value::Object(extra) = self.parse_mapping(next.indent)?
                {
                    map.extend(extra);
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

    use super::{parse_openapi_spec, resolve_schema, validate_value};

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
}
