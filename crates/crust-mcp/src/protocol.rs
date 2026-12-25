//! Line-delimited JSON-RPC 2.0 MCP stdio protocol implementation.

use std::io::{BufRead, Write};

use serde_json::{Map, Value, json};

use crate::runner::CliRunner;
use crate::tools::{list_tools_json, tool_call_to_argv_with_target};

const ERR_PARSE: i64 = -32700;
const ERR_INVALID_REQUEST: i64 = -32600;
const ERR_METHOD_NOT_FOUND: i64 = -32601;
const ERR_INVALID_PARAMS: i64 = -32602;
const ERR_INTERNAL: i64 = -32603;

const SUPPORTED_VERSIONS: &[&str] = &["2025-03-26", "2024-11-05"];
const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";

#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn serve_loop<R: BufRead, W: Write, C: CliRunner>(
    mut reader: R,
    writer: &mut W,
    runner: &C,
) -> Result<(), String> {
    let mut line = String::new();
    loop {
        line.clear();
        let bytes = reader
            .read_line(&mut line)
            .map_err(|err| format!("Failed reading MCP request line: {err}"))?;
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(reply) = handle_line(trimmed, runner) {
            let encoded = serde_json::to_string(&reply)
                .map_err(|err| format!("Failed encoding JSON-RPC response: {err}"))?;
            writeln!(writer, "{encoded}")
                .map_err(|err| format!("Failed writing MCP response: {err}"))?;
            writer
                .flush()
                .map_err(|err| format!("Failed flushing MCP response: {err}"))?;
        }
    }
    Ok(())
}

fn handle_line<C: CliRunner>(raw: &str, runner: &C) -> Option<Value> {
    let parsed: Value = match serde_json::from_str(raw) {
        Ok(val) => val,
        Err(err) => {
            return Some(rpc_error(
                &Value::Null,
                ERR_PARSE,
                &format!("Parse error: {err}"),
            ));
        }
    };

    let Some(req) = parsed.as_object() else {
        return Some(rpc_error(
            &Value::Null,
            ERR_INVALID_REQUEST,
            "Request must be a JSON object",
        ));
    };

    let id = req.get("id").cloned();
    if req.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(rpc_error(
            &id.unwrap_or(Value::Null),
            ERR_INVALID_REQUEST,
            "Missing or unsupported 'jsonrpc' version (expected \"2.0\")",
        ));
    }

    let Some(method) = req.get("method").and_then(Value::as_str) else {
        return Some(rpc_error(
            &id.unwrap_or(Value::Null),
            ERR_INVALID_REQUEST,
            "Missing string 'method'",
        ));
    };

    let Some(req_id) = id else {
        // JSON-RPC notifications omit `id` and never expect a reply.
        return None;
    };

    let params = req.get("params").cloned().unwrap_or(Value::Null);
    let response = match dispatch_method(method, &params, runner) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": req_id, "result": result }),
        Err((code, msg)) => rpc_error(&req_id, code, &msg),
    };
    Some(response)
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}

fn dispatch_method<C: CliRunner>(
    method: &str,
    params: &Value,
    runner: &C,
) -> Result<Value, (i64, String)> {
    match method {
        "initialize" => Ok(handle_initialize(params)),
        "ping" | "notifications/initialized" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": list_tools_json() })),
        "tools/call" => handle_tools_call(params, runner),
        "resources/list" => Ok(handle_resources_list()),
        "resources/read" => handle_resources_read(params, runner),
        "prompts/list" => Ok(handle_prompts_list()),
        "prompts/get" => handle_prompts_get(params),
        _ => Err((ERR_METHOD_NOT_FOUND, format!("Method '{method}' not found"))),
    }
}

fn handle_initialize(params: &Value) -> Value {
    let requested = params
        .as_object()
        .and_then(|obj| obj.get("protocolVersion"))
        .and_then(Value::as_str);
    let negotiated = requested
        .filter(|ver| SUPPORTED_VERSIONS.contains(ver))
        .unwrap_or(DEFAULT_PROTOCOL_VERSION);
    json!({
        "protocolVersion": negotiated,
        "capabilities": {
            "tools": {},
            "resources": {},
            "prompts": {},
        },
        "serverInfo": {
            "name": "crust-mcp",
            "version": crust_core::version::release_version(),
        }
    })
}

fn handle_tools_call<C: CliRunner>(params: &Value, runner: &C) -> Result<Value, (i64, String)> {
    let map = params.as_object().ok_or_else(|| {
        (
            ERR_INVALID_PARAMS,
            "tools/call params must be an object".to_owned(),
        )
    })?;
    let name = map.get("name").and_then(Value::as_str).ok_or_else(|| {
        (
            ERR_INVALID_PARAMS,
            "tools/call requires string 'name'".to_owned(),
        )
    })?;
    let arguments = map.get("arguments").unwrap_or(&Value::Null);
    let argv = tool_call_to_argv_with_target(name, arguments, runner.has_default_file())
        .map_err(|msg| (ERR_INVALID_PARAMS, msg))?;

    match runner.run(&argv) {
        Ok(res) if res.exit_code == 0 => Ok(format_tool_success(name, &res.stdout)),
        Ok(res) => {
            let err_text = if res.stderr.trim().is_empty() {
                format!(
                    "crust-cli exited with code {}:\n{}",
                    res.exit_code,
                    res.stdout.trim()
                )
            } else {
                res.stderr.trim().to_owned()
            };
            Ok(json!({
                "content": [{ "type": "text", "text": err_text }],
                "isError": true,
            }))
        }
        Err(err) => Ok(json!({
            "content": [{ "type": "text", "text": err }],
            "isError": true,
        })),
    }
}

fn format_tool_success(tool_name: &str, stdout: &str) -> Value {
    let trimmed = stdout.trim();
    if tool_name == "canvas_png"
        && let Ok(parsed) = serde_json::from_str::<Value>(trimmed)
        && let Some(b64) = parsed.get("png_base64").and_then(Value::as_str)
    {
        return json!({
            "content": [
                { "type": "image", "data": b64, "mimeType": "image/png" },
                { "type": "text", "text": trimmed },
            ],
            "isError": false,
        });
    }
    json!({
        "content": [{ "type": "text", "text": trimmed }],
        "isError": false,
    })
}

fn handle_resources_list() -> Value {
    json!({
        "resources": [
            {
                "uri": "crust://state",
                "name": "Canvas State",
                "description": "Live or headless Crust canvas dimensions, colors, tool, and selection metadata.",
                "mimeType": "application/json",
            },
            {
                "uri": "crust://canvas.png",
                "name": "Canvas PNG",
                "description": "Current Crust canvas rendered as a base64-encoded PNG image.",
                "mimeType": "image/png",
            },
            {
                "uri": "crust://openapi.yaml",
                "name": "OpenAPI Specification",
                "description": "Embedded Crust OpenAPI 3.1 HTTP specification.",
                "mimeType": "application/yaml",
            }
        ]
    })
}

fn handle_resources_read<C: CliRunner>(params: &Value, runner: &C) -> Result<Value, (i64, String)> {
    let map = params.as_object().ok_or_else(|| {
        (
            ERR_INVALID_PARAMS,
            "resources/read params must be an object".to_owned(),
        )
    })?;
    let uri = map.get("uri").and_then(Value::as_str).ok_or_else(|| {
        (
            ERR_INVALID_PARAMS,
            "resources/read requires string 'uri'".to_owned(),
        )
    })?;

    match uri {
        "crust://state" => {
            let val = run_cli_json(&["state".to_owned(), "--json".to_owned()], runner)?;
            let text = serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string());
            Ok(json!({
                "contents": [{ "uri": uri, "mimeType": "application/json", "text": text }]
            }))
        }
        "crust://canvas.png" => {
            let val = run_cli_json(
                &["canvas".to_owned(), "png".to_owned(), "--json".to_owned()],
                runner,
            )?;
            let b64 = val
                .get("png_base64")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    (
                        ERR_INTERNAL,
                        "crust-cli canvas png omitted 'png_base64'".to_owned(),
                    )
                })?;
            Ok(json!({
                "contents": [{ "uri": uri, "mimeType": "image/png", "blob": b64 }]
            }))
        }
        "crust://openapi.yaml" => {
            let val = run_cli_json(&["openapi".to_owned(), "--json".to_owned()], runner)?;
            let yaml = val
                .get("yaml")
                .and_then(Value::as_str)
                .ok_or_else(|| (ERR_INTERNAL, "crust-cli openapi omitted 'yaml'".to_owned()))?;
            Ok(json!({
                "contents": [{ "uri": uri, "mimeType": "application/yaml", "text": yaml }]
            }))
        }
        _ => Err((ERR_INVALID_PARAMS, format!("Unknown resource URI '{uri}'"))),
    }
}

fn run_cli_json<C: CliRunner>(argv: &[String], runner: &C) -> Result<Value, (i64, String)> {
    let res = runner.run(argv).map_err(|err| (ERR_INTERNAL, err))?;
    if res.exit_code != 0 {
        let msg = if res.stderr.trim().is_empty() {
            format!("crust-cli exited with code {}", res.exit_code)
        } else {
            res.stderr.trim().to_owned()
        };
        return Err((ERR_INTERNAL, msg));
    }
    serde_json::from_str::<Value>(res.stdout.trim())
        .map_err(|err| (ERR_INTERNAL, format!("Invalid JSON from crust-cli: {err}")))
}

fn handle_prompts_list() -> Value {
    json!({
        "prompts": [
            {
                "name": "pixel_art_sprite",
                "description": "Guide creating a crisp pixel-art sprite in Crust from scratch.",
                "arguments": [
                    { "name": "subject", "description": "Sprite subject to draw", "required": true },
                    { "name": "size", "description": "Square sprite dimension (e.g. 16 or 32)", "required": false }
                ]
            },
            {
                "name": "annotate_screenshot",
                "description": "Guide loading an existing PNG and highlighting areas with shapes and text.",
                "arguments": [
                    { "name": "path", "description": "PNG file path to open and annotate", "required": true },
                    { "name": "note", "description": "Callout text label", "required": false }
                ]
            },
            {
                "name": "inspect_and_transform",
                "description": "Inspect live canvas state/PNG and apply safe orientation or color transforms.",
                "arguments": [
                    { "name": "operation", "description": "Transform operation name", "required": true }
                ]
            }
        ]
    })
}

fn handle_prompts_get(params: &Value) -> Result<Value, (i64, String)> {
    let map = params.as_object().ok_or_else(|| {
        (
            ERR_INVALID_PARAMS,
            "prompts/get params must be an object".to_owned(),
        )
    })?;
    let name = map.get("name").and_then(Value::as_str).ok_or_else(|| {
        (
            ERR_INVALID_PARAMS,
            "prompts/get requires string 'name'".to_owned(),
        )
    })?;
    let args = map
        .get("arguments")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_else(Map::new);

    let (description, prompt_text) = match name {
        "pixel_art_sprite" => {
            let subject = args
                .get("subject")
                .and_then(Value::as_str)
                .unwrap_or("icon");
            let size = args.get("size").and_then(Value::as_str).unwrap_or("32");
            (
                "Create a crisp pixel-art sprite",
                format!(
                    "Call `canvas_new` with {size}x{size} dimensions, outline '{subject}' via `draw_stroke` (`pencil`, size 1) and `draw_shape`, fill regions via `draw_fill`, and inspect the output with `canvas_png`."
                ),
            )
        }
        "annotate_screenshot" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("image.png");
            let note = args.get("note").and_then(Value::as_str).unwrap_or("Review");
            (
                "Annotate an existing PNG screenshot",
                format!(
                    "Call `canvas_open` on '{path}', highlight target regions using `draw_shape` (`rect` outline, `#FF3B30`), stamp label '{note}' with `draw_text`, and export via `canvas_save` or `canvas_png`."
                ),
            )
        }
        "inspect_and_transform" => {
            let op = args
                .get("operation")
                .and_then(Value::as_str)
                .unwrap_or("flip_horizontal");
            (
                "Inspect and transform canvas",
                format!(
                    "Read `crust://state` and `crust://canvas.png` first, then run `transform_apply` with operation '{op}' (or `history_undo` if rollback is needed)."
                ),
            )
        }
        _ => return Err((ERR_INVALID_PARAMS, format!("Unknown prompt '{name}'"))),
    };

    Ok(json!({
        "description": description,
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": prompt_text }
        }]
    }))
}
