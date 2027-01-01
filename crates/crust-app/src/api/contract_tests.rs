//! YAML-derived `OpenAPI` contract parity tests covering `crust-cli` encoding,
//! schema validation, real `crust-app` route decoding, and an in-process round-trip.

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crust_core::{Canvas, Color, Point, SelectionRect};
use serde_json::{Map, Value, json};

use super::handlers::{
    OPENAPI_YAML, RouteDispatch, execute_command, resolve_route, update_check_to_response,
};
use super::http::HttpResponse;
use super::openapi_validator::{
    OpenApiSpec, OperationContract, parse_openapi_spec, resolve_schema, validate_value,
};
use super::{ApiConfig, ApiServerHandle};
use crate::api::tests::temp_dir;
use crate::state::{ActiveSelection, PaintAppState, PointerButton};
use crate::updates::UpdateCheckState;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const CAPTURE_TOKEN: &str = "contract-capture-token";

enum SampleSource {
    Cli(&'static [&'static str]),
    CliOwned(Vec<String>),
    ServerOnly,
}

struct SampleFixtures {
    open: String,
    place: String,
    save: String,
}

struct CapturedRequest {
    method: String,
    path: String,
    auth: Option<String>,
    body: Option<Value>,
}

struct CliCaptureServer;

impl CliCaptureServer {
    fn capture(args: &[String]) -> CapturedRequest {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = Arc::clone(&done);

        let handle = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                if done_flag.load(Ordering::Acquire) {
                    return None;
                }
                match listener.accept() {
                    Ok((stream, _)) => return Some(read_and_reply(stream)),
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(err) => panic!("capture accept failed: {err}"),
                }
            }
            None
        });

        let mut full = vec![
            "--url".to_owned(),
            url,
            "--token".to_owned(),
            CAPTURE_TOKEN.to_owned(),
            "--json".to_owned(),
        ];
        full.extend_from_slice(args);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = crust_cli::run(&full, &mut out, &mut err);
        done.store(true, Ordering::Release);
        let captured = handle.join().unwrap();
        assert_eq!(
            code,
            0,
            "crust-cli failed for {args:?}: {}",
            String::from_utf8_lossy(&err)
        );
        captured.unwrap_or_else(|| panic!("crust-cli sent no HTTP request for {args:?}"))
    }
}

fn read_and_reply(stream: std::net::TcpStream) -> CapturedRequest {
    let mut writer = stream.try_clone().unwrap();
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).unwrap();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();

    let mut content_len = 0_usize;
    let mut auth = None;
    loop {
        let mut header = String::new();
        let n = reader.read_line(&mut header).unwrap();
        if n == 0 || header == "\r\n" || header == "\n" {
            break;
        }
        if let Some((name, val)) = header.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_len = val.trim().parse().unwrap_or(0);
            } else if name.trim().eq_ignore_ascii_case("authorization") {
                auth = Some(val.trim().to_owned());
            }
        }
    }

    let mut raw_body = vec![0_u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut raw_body).unwrap();
    }
    let body = if raw_body.is_empty() {
        None
    } else {
        Some(serde_json::from_slice(&raw_body).unwrap())
    };
    writer
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
        )
        .unwrap();
    let _ = writer.flush();
    CapturedRequest {
        method,
        path,
        auth,
        body,
    }
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct RoundTripCleanup {
    stop: Arc<AtomicBool>,
    ui_thread: Option<thread::JoinHandle<()>>,
    server: Option<ApiServerHandle>,
    dir: PathBuf,
}

impl Drop for RoundTripCleanup {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.ui_thread.take() {
            let _ = handle.join();
        }
        drop(self.server.take());
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn owned_args(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}

fn media_type_base(content_type: &str) -> &str {
    content_type
        .split(';')
        .next()
        .unwrap_or(content_type)
        .trim()
}

fn meta_and_canvas_samples(f: &SampleFixtures) -> Vec<(&'static str, &'static str, SampleSource)> {
    let cli = SampleSource::Cli;
    vec![
        ("GET", "/openapi.yaml", SampleSource::ServerOnly),
        ("GET", "/v1/meta", SampleSource::ServerOnly),
        ("GET", "/v1/health", cli(&["health"])),
        ("GET", "/v1/updates/check", cli(&["update", "check"])),
        ("GET", "/v1/state", cli(&["state"])),
        ("GET", "/v1/canvas/png", cli(&["canvas", "png"])),
        (
            "POST",
            "/v1/canvas/new",
            cli(&[
                "canvas",
                "new",
                "--width",
                "12",
                "--height",
                "8",
                "--fill",
                "#FFFFFFFF",
            ]),
        ),
        (
            "POST",
            "/v1/canvas/open",
            SampleSource::CliOwned(owned_args(&["canvas", "open", "--path", &f.open])),
        ),
        (
            "POST",
            "/v1/canvas/place",
            SampleSource::CliOwned(owned_args(&[
                "canvas", "place", "--path", &f.place, "--at", "1,1", "--commit",
            ])),
        ),
        (
            "POST",
            "/v1/canvas/save",
            SampleSource::CliOwned(owned_args(&["canvas", "save", "--path", &f.save])),
        ),
        (
            "POST",
            "/v1/canvas/resize",
            cli(&[
                "canvas",
                "resize",
                "--width",
                "16",
                "--height",
                "12",
                "--mode",
                "crop",
                "--fill",
                "#0000FFFF",
            ]),
        ),
        (
            "POST",
            "/v1/canvas/resize",
            cli(&[
                "canvas", "resize", "--width", "14", "--height", "10", "--mode", "stretch",
            ]),
        ),
        (
            "POST",
            "/v1/canvas/clear",
            cli(&["canvas", "clear", "--fill", "#EEEEEEFF"]),
        ),
    ]
}

fn draw_samples() -> Vec<(&'static str, &'static str, SampleSource)> {
    let cli = SampleSource::Cli;
    let stroke: &[&str] = &[
        "draw",
        "stroke",
        "--tool",
        "pencil",
        "--color",
        "#FF0000FF",
        "--size",
        "2",
        "--tip",
        "square",
        "--point",
        "1,1",
        "--point",
        "3,2",
    ];
    let shape: &[&str] = &[
        "draw",
        "shape",
        "--kind",
        "rect",
        "--from",
        "1,1",
        "--to",
        "5,4",
        "--color",
        "#00FF00FF",
        "--fill-mode",
        "both",
        "--fill-color",
        "#0000FFFF",
        "--thickness",
        "2",
    ];
    let fill: &[&str] = &[
        "draw",
        "fill",
        "--x",
        "0",
        "--y",
        "0",
        "--color",
        "#112233FF",
    ];
    let text: &[&str] = &[
        "draw",
        "text",
        "--x",
        "0",
        "--y",
        "0",
        "--text",
        "HI",
        "--scale",
        "1",
        "--color",
        "#000000FF",
        "--align",
        "center",
        "--outline-width",
        "1",
        "--outline-color",
        "#FFFFFFFF",
    ];
    let eye: &[&str] = &[
        "draw",
        "eyedropper",
        "--x",
        "1",
        "--y",
        "1",
        "--slot",
        "primary",
    ];
    vec![
        ("POST", "/v1/draw/stroke", cli(stroke)),
        ("POST", "/v1/draw/shape", cli(shape)),
        ("POST", "/v1/draw/fill", cli(fill)),
        ("POST", "/v1/draw/text", cli(text)),
        ("POST", "/v1/draw/eyedropper", cli(eye)),
    ]
}

fn selection_and_view_samples() -> Vec<(&'static str, &'static str, SampleSource)> {
    let cli = SampleSource::Cli;
    vec![
        (
            "POST",
            "/v1/selection/set",
            cli(&[
                "select", "set", "--x", "1", "--y", "1", "--width", "4", "--height", "4",
            ]),
        ),
        (
            "POST",
            "/v1/selection/move",
            cli(&["select", "move", "--dx", "1", "--dy", "1"]),
        ),
        ("POST", "/v1/selection/commit", cli(&["select", "commit"])),
        ("POST", "/v1/selection/cancel", cli(&["select", "cancel"])),
        ("POST", "/v1/selection/cut", cli(&["select", "cut"])),
        ("POST", "/v1/selection/copy", cli(&["select", "copy"])),
        (
            "POST",
            "/v1/selection/paste",
            cli(&[
                "select", "paste", "--at", "2,2", "--width", "3", "--height", "3", "--alpha",
            ]),
        ),
        (
            "POST",
            "/v1/selection/resize",
            cli(&["select", "resize", "--width", "5", "--height", "5"]),
        ),
        ("POST", "/v1/selection/delete", cli(&["select", "delete"])),
        ("POST", "/v1/selection/crop", cli(&["select", "crop"])),
        (
            "POST",
            "/v1/transform",
            cli(&["transform", "--op", "rotate_90_cw", "--target", "canvas"]),
        ),
        (
            "POST",
            "/v1/history/undo",
            cli(&["history", "undo", "--steps", "1"]),
        ),
        (
            "POST",
            "/v1/history/redo",
            cli(&["history", "redo", "--steps", "1"]),
        ),
        (
            "POST",
            "/v1/view/zoom",
            cli(&["view", "zoom", "--factor", "2"]),
        ),
        (
            "POST",
            "/v1/view/zoom",
            cli(&["view", "zoom", "--step", "reset"]),
        ),
    ]
}

fn write_fixture_pngs(dir: &Path) -> SampleFixtures {
    let open = dir.join("open.png");
    let place = dir.join("place.png");
    let save = dir.join("save.png");
    fs::write(
        &open,
        Canvas::new(12, 8, Color::WHITE)
            .unwrap()
            .to_png_bytes()
            .unwrap(),
    )
    .unwrap();
    fs::write(
        &place,
        Canvas::new(4, 4, Color::GREEN)
            .unwrap()
            .to_png_bytes()
            .unwrap(),
    )
    .unwrap();
    SampleFixtures {
        open: open.display().to_string(),
        place: place.display().to_string(),
        save: save.display().to_string(),
    }
}

fn verify_method_mismatch(method: &str, path: &str) {
    let wrong = if method == "GET" { "POST" } else { "GET" };
    let err = resolve_route(wrong, path, b"").unwrap_err();
    assert_eq!(err.status, 405, "{wrong} {path} must return 405");
    assert_eq!(err.code, "method_not_allowed");
    assert!(
        err.message.contains(method),
        "{wrong} {path} must name allowed method {method}, got '{}'",
        err.message
    );
}

fn verify_object_drift(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    schema: &Value,
    sample: &Value,
) -> Result<(), String> {
    let (Some(obj), Some(base_map)) = (schema.as_object(), sample.as_object()) else {
        return Ok(());
    };

    if obj.get("additionalProperties").and_then(Value::as_bool) == Some(false) {
        let mut bad = base_map.clone();
        bad.insert("__unexpected_contract_field__".to_owned(), json!(1));
        assert_rejected(
            spec,
            method,
            path,
            schema,
            &Value::Object(bad),
            "extra field",
        )?;
    }

    verify_omission_parity(spec, method, path, schema, base_map)?;

    if let Some(props) = obj.get("properties").and_then(Value::as_object) {
        verify_property_enums_and_bounds(spec, method, path, schema, props, base_map)?;
    }
    Ok(())
}

fn verify_omission_parity(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    schema: &Value,
    base_map: &Map<String, Value>,
) -> Result<(), String> {
    for field in base_map.keys() {
        let mut omitted = base_map.clone();
        omitted.remove(field);
        assert_omission_matches(spec, method, path, schema, omitted, field)?;
    }
    if let Some(deps) = schema.get("dependentRequired").and_then(Value::as_object) {
        for (trigger, reqs_node) in deps {
            if !base_map.contains_key(trigger) {
                continue;
            }
            let Some(reqs) = reqs_node.as_array() else {
                continue;
            };
            let mut omitted = base_map.clone();
            omitted.remove(trigger);
            for req in reqs.iter().filter_map(Value::as_str) {
                omitted.remove(req);
            }
            assert_omission_matches(
                spec,
                method,
                path,
                schema,
                omitted,
                &format!("{trigger}+dependents"),
            )?;
        }
    }
    Ok(())
}

fn assert_omission_matches(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    schema: &Value,
    omitted: Map<String, Value>,
    label: &str,
) -> Result<(), String> {
    let omitted_val = Value::Object(omitted);
    let yaml_ok = validate_value(&spec.root, schema, &omitted_val, "$").is_ok();
    let raw = serde_json::to_vec(&omitted_val).map_err(|err| err.to_string())?;
    let server_ok = resolve_route(method, path, &raw).is_ok();
    if yaml_ok != server_ok {
        return Err(format!(
            "{method} {path} omission parity mismatch for '{label}': yaml_ok={yaml_ok}, server_ok={server_ok}"
        ));
    }
    Ok(())
}

fn assert_rejected(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    schema: &Value,
    val: &Value,
    label: &str,
) -> Result<(), String> {
    if validate_value(&spec.root, schema, val, "$").is_ok() {
        return Err(format!("{method} {path} yaml accepted {label}"));
    }
    let raw = serde_json::to_vec(val).map_err(|err| err.to_string())?;
    if resolve_route(method, path, &raw).is_ok() {
        return Err(format!("{method} {path} server accepted {label}"));
    }
    Ok(())
}

struct DriftTarget<'a> {
    spec: &'a OpenApiSpec,
    method: &'a str,
    path: &'a str,
    schema: &'a Value,
    base_map: &'a Map<String, Value>,
}

fn verify_property_enums_and_bounds(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    parent_schema: &Value,
    props: &Map<String, Value>,
    base_map: &Map<String, Value>,
) -> Result<(), String> {
    let target = DriftTarget {
        spec,
        method,
        path,
        schema: parent_schema,
        base_map,
    };
    for (name, prop_ref) in props {
        let prop = resolve_schema(&spec.root, prop_ref)?;
        if let Some(values) = prop.get("enum").and_then(Value::as_array) {
            for val in values {
                let mut ok = base_map.clone();
                ok.insert(name.clone(), val.clone());
                let ok_val = Value::Object(ok);
                validate_value(&spec.root, parent_schema, &ok_val, "$")?;
                let raw = serde_json::to_vec(&ok_val).map_err(|err| err.to_string())?;
                resolve_route(method, path, &raw).map_err(|err| {
                    format!("{method} {path} rejected {name}={val}: {}", err.message)
                })?;
            }
            let mut bad = base_map.clone();
            bad.insert(name.clone(), json!("__invalid_enum__"));
            assert_rejected(spec, method, path, parent_schema, &Value::Object(bad), name)?;
        }
        verify_numeric_bounds(&target, name, &prop)?;
        verify_array_bounds(&target, name, &prop)?;
    }
    Ok(())
}

fn verify_array_bounds(target: &DriftTarget<'_>, name: &str, prop: &Value) -> Result<(), String> {
    if prop.get("type").and_then(Value::as_str) != Some("array") {
        return Ok(());
    }
    let Some(sample_item) = target
        .base_map
        .get(name)
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
    else {
        return Ok(());
    };
    let mut lengths = vec![0_usize];
    if let Some(min) = prop.get("minItems").and_then(Value::as_u64) {
        let min_len = usize::try_from(min).map_err(|err| err.to_string())?;
        lengths.push(min_len);
        if min_len > 1 {
            lengths.push(min_len - 1);
        }
    }
    if let Some(max) = prop.get("maxItems").and_then(Value::as_u64) {
        let max_len = usize::try_from(max).map_err(|err| err.to_string())?;
        lengths.push(max_len);
        lengths.push(max_len + 1);
    } else {
        lengths.push(10_001);
    }
    for len in lengths {
        let mut mutated = target.base_map.clone();
        mutated.insert(
            name.to_owned(),
            Value::Array(vec![sample_item.clone(); len]),
        );
        assert_omission_matches(
            target.spec,
            target.method,
            target.path,
            target.schema,
            mutated,
            &format!("{name}[len={len}]"),
        )?;
    }
    Ok(())
}

fn verify_numeric_bounds(target: &DriftTarget<'_>, name: &str, prop: &Value) -> Result<(), String> {
    if !target.base_map.contains_key(name) {
        return Ok(());
    }
    let (spec, method, path, parent_schema, base_map) = (
        target.spec,
        target.method,
        target.path,
        target.schema,
        target.base_map,
    );
    let kind = prop.get("type").and_then(Value::as_str);
    let mut ok_vals = Vec::new();
    let mut bad_vals = Vec::new();
    if kind == Some("integer") {
        if let Some(min) = prop.get("minimum").and_then(Value::as_i64) {
            ok_vals.push(json!(min));
            bad_vals.push(json!(min - 1));
        }
        if let Some(max) = prop.get("maximum").and_then(Value::as_i64) {
            ok_vals.push(json!(max));
            bad_vals.push(json!(max + 1));
        }
    } else if kind == Some("number") {
        if let Some(min) = prop.get("minimum").and_then(Value::as_f64) {
            ok_vals.push(json!(min));
            bad_vals.push(json!(min - 1.0));
        }
        if let Some(max) = prop.get("maximum").and_then(Value::as_f64) {
            ok_vals.push(json!(max));
            bad_vals.push(json!(max + 1.0));
        }
    }
    for ok in ok_vals {
        let mut mutated = base_map.clone();
        mutated.insert(name.to_owned(), ok.clone());
        let val = Value::Object(mutated);
        validate_value(&spec.root, parent_schema, &val, "$")?;
        let raw = serde_json::to_vec(&val).map_err(|err| err.to_string())?;
        resolve_route(method, path, &raw).map_err(|err| {
            format!(
                "{method} {path} rejected bound {name}={ok}: {}",
                err.message
            )
        })?;
    }
    for bad in bad_vals {
        let mut mutated = base_map.clone();
        mutated.insert(name.to_owned(), bad.clone());
        assert_rejected(
            spec,
            method,
            path,
            parent_schema,
            &Value::Object(mutated),
            &format!("{name}={bad}"),
        )?;
    }
    Ok(())
}

fn verify_request_presence(
    method: &str,
    path: &str,
    contract: &OperationContract,
    body_opt: Option<&Value>,
) -> Result<(), String> {
    if body_opt.is_some() && contract.request_schema.is_none() {
        return Err(format!(
            "{method} {path} emits JSON without a YAML request schema"
        ));
    }
    if body_opt.is_none() && contract.request_required {
        return Err(format!("{method} {path} requires a request body"));
    }
    Ok(())
}

fn verify_response_against_schema(
    spec: &OpenApiSpec,
    contract: &OperationContract,
    method: &str,
    path: &str,
    raw_body: &[u8],
) -> Result<(), String> {
    match resolve_route(method, path, raw_body).map_err(|e| e.message)? {
        RouteDispatch::OpenApiYaml => {
            let resp = HttpResponse::ok_yaml(OPENAPI_YAML.as_bytes());
            check_media_type(method, path, contract, resp.content_type)?;
            let schema = contract
                .response_200_schema
                .as_ref()
                .ok_or_else(|| format!("{method} {path} missing 200 YAML schema"))?;
            validate_value(
                &spec.root,
                schema,
                &Value::String(OPENAPI_YAML.to_owned()),
                &format!("{method} {path} 200"),
            )?;
        }
        RouteDispatch::UpdatesCheck => {
            let schema = contract
                .response_200_schema
                .as_ref()
                .ok_or_else(|| format!("{method} {path} missing 200 schema"))?;
            for outcome in [
                UpdateCheckState::UpToDate {
                    current: "0.1.0".to_owned(),
                    latest: "0.1.0".to_owned(),
                    release_url: "https://github.com/LesserLasagna/Crust/releases/latest"
                        .to_owned(),
                },
                UpdateCheckState::UpdateAvailable {
                    current: "0.1.0".to_owned(),
                    latest: "0.2.0".to_owned(),
                    tag_name: "v0.2.0".to_owned(),
                    release_name: "v0.2.0".to_owned(),
                    release_url: "https://github.com/LesserLasagna/Crust/releases/tag/v0.2.0"
                        .to_owned(),
                    notes_excerpt: Some("Release notes".to_owned()),
                },
            ] {
                let resp = update_check_to_response(outcome);
                assert_eq!(resp.status, 200);
                check_media_type(method, path, contract, resp.content_type)?;
                let json: Value = serde_json::from_slice(&resp.body).map_err(|e| e.to_string())?;
                validate_value(&spec.root, schema, &json, &format!("{method} {path} 200"))?;
            }
        }
        RouteDispatch::Bridge(cmd) => {
            let mut state = seeded_state_for_route(path);
            let resp = execute_command(&mut state, cmd);
            assert_eq!(
                resp.status,
                200,
                "{method} {path}: {}",
                String::from_utf8_lossy(&resp.body)
            );
            let actual_ct = check_media_type(method, path, contract, resp.content_type)?;
            match actual_ct {
                "application/json" => {
                    let schema = contract
                        .response_200_schema
                        .as_ref()
                        .ok_or_else(|| format!("{method} {path} missing 200 JSON schema"))?;
                    let json: Value =
                        serde_json::from_slice(&resp.body).map_err(|e| e.to_string())?;
                    validate_value(&spec.root, schema, &json, &format!("{method} {path} 200"))?;
                }
                "image/png" => {
                    let schema = contract
                        .response_200_schema
                        .as_ref()
                        .ok_or_else(|| format!("{method} {path} missing 200 PNG schema"))?;
                    let resolved = resolve_schema(&spec.root, schema)?;
                    if resolved.get("type").and_then(Value::as_str) != Some("string")
                        || resolved.get("format").and_then(Value::as_str) != Some("binary")
                    {
                        return Err(format!(
                            "{method} {path} PNG 200 schema must be string with format binary"
                        ));
                    }
                    let body_str = String::from_utf8_lossy(&resp.body).into_owned();
                    validate_value(
                        &spec.root,
                        schema,
                        &Value::String(body_str),
                        &format!("{method} {path} 200"),
                    )?;
                    if !resp.body.starts_with(PNG_MAGIC) {
                        return Err(format!("{method} {path} body lacks PNG magic header"));
                    }
                }
                other => return Err(format!("{method} {path} unexpected media type '{other}'")),
            }
        }
    }
    Ok(())
}

fn check_media_type<'a>(
    method: &str,
    path: &str,
    contract: &OperationContract,
    content_type: &'a str,
) -> Result<&'a str, String> {
    let actual = media_type_base(content_type);
    if contract.response_200_content_type.as_deref() != Some(actual) {
        return Err(format!(
            "{method} {path} media type mismatch: yaml={:?}, server={actual}",
            contract.response_200_content_type
        ));
    }
    Ok(actual)
}

fn seeded_state_for_route(path: &str) -> PaintAppState {
    let mut state = PaintAppState::with_canvas(Canvas::new(12, 10, Color::WHITE).unwrap());
    if path.starts_with("/v1/history/") {
        state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
        state.end_stroke();
        state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
        state.end_stroke();
        assert!(state.undo());
    }
    if path.starts_with("/v1/selection/") && path != "/v1/selection/set" {
        state.selection = Some(ActiveSelection {
            bounds: SelectionRect {
                x: 1,
                y: 1,
                width: 4,
                height: 4,
            },
            floating: None,
        });
        state.copy_selection();
    }
    state
}

fn verify_request_drift(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    req_schema: &Value,
    body_val: &Value,
    checked_drift: &mut BTreeSet<(String, String)>,
) -> Result<(), String> {
    let resolved = resolve_schema(&spec.root, req_schema)?;
    let key = (method.to_owned(), path.to_owned());
    if let Some(branches) = resolved.get("oneOf").and_then(Value::as_array) {
        let matching = branches
            .iter()
            .find(|branch| validate_value(&spec.root, branch, body_val, "$").is_ok())
            .ok_or_else(|| format!("{method} {path} matched no oneOf branch"))?;
        let branch_schema = resolve_schema(&spec.root, matching)?;
        verify_object_drift(spec, method, path, &branch_schema, body_val)?;
        if checked_drift.insert(key) && path == "/v1/view/zoom" {
            assert_rejected(
                spec,
                method,
                path,
                req_schema,
                &json!({"factor": 2.0, "step": "in"}),
                "both oneOf branches",
            )?;
        }
    } else if checked_drift.insert(key) {
        verify_object_drift(spec, method, path, &resolved, body_val)?;
    }
    Ok(())
}

fn round_trip_steps(saved_str: &str) -> Vec<(&'static str, &'static str, Vec<&str>)> {
    let fixed: &[(&str, &str, &str)] = &[
        ("GET", "/v1/health", "health"),
        (
            "POST",
            "/v1/canvas/new",
            "canvas new --width 12 --height 8 --fill #FFFFFFFF",
        ),
        (
            "POST",
            "/v1/draw/fill",
            "draw fill --x 0 --y 0 --color #EEEEEEEE",
        ),
        (
            "POST",
            "/v1/draw/shape",
            "draw shape --kind rect --from 1,1 --to 6,5 --color #FF0000FF",
        ),
        (
            "POST",
            "/v1/draw/stroke",
            "draw stroke --tool pencil --color #0000FFFF --size 1 --point 2,2 --point 4,2",
        ),
        (
            "POST",
            "/v1/draw/text",
            "draw text --x 0 --y 0 --text A --scale 1",
        ),
        (
            "POST",
            "/v1/draw/eyedropper",
            "draw eyedropper --x 2 --y 2 --slot primary",
        ),
        (
            "POST",
            "/v1/selection/set",
            "select set --x 1 --y 1 --width 4 --height 4",
        ),
        ("POST", "/v1/selection/copy", "select copy"),
        (
            "POST",
            "/v1/selection/paste",
            "select paste --at 5,2 --alpha",
        ),
        ("POST", "/v1/selection/commit", "select commit"),
        (
            "POST",
            "/v1/transform",
            "transform --op flip_horizontal --target canvas",
        ),
        ("POST", "/v1/history/undo", "history undo --steps 1"),
        ("POST", "/v1/history/redo", "history redo --steps 1"),
        ("POST", "/v1/view/zoom", "view zoom --factor 2"),
        ("POST", "/v1/view/zoom", "view zoom --step reset"),
        ("GET", "/v1/state", "state"),
    ];
    let mut steps: Vec<(&'static str, &'static str, Vec<&str>)> = fixed
        .iter()
        .map(|&(m, p, cmd)| (m, p, cmd.split_whitespace().collect()))
        .collect();
    steps.push((
        "POST",
        "/v1/canvas/save",
        vec!["canvas", "save", "--path", saved_str],
    ));
    steps
}

#[test]
fn openapi_operations_pass_cli_encoding_yaml_validation_and_server_decoding() {
    let spec = parse_openapi_spec(OPENAPI_YAML).unwrap();
    assert!(spec.operations.len() >= 30);

    let (mut cli_yaml, mut cli_err) = (Vec::new(), Vec::new());
    assert_eq!(
        crust_cli::run(&owned_args(&["openapi"]), &mut cli_yaml, &mut cli_err),
        0
    );
    assert_eq!(String::from_utf8(cli_yaml).unwrap(), OPENAPI_YAML);

    let dir = TempDirGuard(temp_dir("contract-parity"));
    let fixtures = write_fixture_pngs(&dir.0);
    let mut samples = meta_and_canvas_samples(&fixtures);
    samples.extend(draw_samples());
    samples.extend(selection_and_view_samples());

    let mut covered = BTreeSet::new();
    let mut checked_drift = BTreeSet::new();
    for (expected_method, expected_path, source) in samples {
        let key = (expected_method.to_owned(), expected_path.to_owned());
        let contract = spec.operations.get(&key).unwrap_or_else(|| {
            panic!("sample {expected_method} {expected_path} missing from YAML")
        });
        assert_eq!(contract.auth_required, expected_path.starts_with("/v1/"));
        covered.insert(key);

        let (method, path, body_opt) = match source {
            SampleSource::ServerOnly => {
                (expected_method.to_owned(), expected_path.to_owned(), None)
            }
            SampleSource::Cli(args) => {
                capture_and_assert(&owned_args(args), expected_method, expected_path)
            }
            SampleSource::CliOwned(args) => {
                capture_and_assert(&args, expected_method, expected_path)
            }
        };

        verify_method_mismatch(&method, &path);
        verify_request_presence(&method, &path, contract, body_opt.as_ref()).unwrap();
        let raw_bytes = body_opt
            .as_ref()
            .map_or_else(Vec::new, |v| serde_json::to_vec(v).unwrap());
        if let Some(req_schema) = &contract.request_schema
            && let Some(body_val) = &body_opt
        {
            validate_value(
                &spec.root,
                req_schema,
                body_val,
                &format!("{method} {path} req"),
            )
            .unwrap();
            verify_request_drift(
                &spec,
                &method,
                &path,
                req_schema,
                body_val,
                &mut checked_drift,
            )
            .unwrap();
        }
        verify_response_against_schema(&spec, contract, &method, &path, &raw_bytes).unwrap();
    }

    let yaml_ops: BTreeSet<(String, String)> = spec.operations.keys().cloned().collect();
    assert_eq!(
        covered, yaml_ops,
        "sample table must cover every YAML operation 1:1"
    );
}

fn capture_and_assert(
    args: &[String],
    expected_method: &str,
    expected_path: &str,
) -> (String, String, Option<Value>) {
    let req = CliCaptureServer::capture(args);
    assert_eq!(
        (req.method.as_str(), req.path.as_str()),
        (expected_method, expected_path)
    );
    assert_eq!(req.auth.as_deref(), Some("Bearer contract-capture-token"));
    (req.method, req.path, req.body)
}

#[test]
fn parity_helpers_catch_request_drift_regressions_with_positive_controls() {
    let mut spec = parse_openapi_spec(OPENAPI_YAML).unwrap();

    let canvas_sample = json!({"width": 12, "height": 8, "fill": "#FFFFFFFF"});
    let orig_canvas = spec.root["components"]["schemas"]["CanvasNewRequest"].clone();
    assert!(
        verify_object_drift(
            &spec,
            "POST",
            "/v1/canvas/new",
            &orig_canvas,
            &canvas_sample
        )
        .is_ok()
    );
    let canvas_req = spec.root["components"]["schemas"]["CanvasNewRequest"]["required"]
        .as_array_mut()
        .unwrap();
    canvas_req.retain(|v| v != "width");
    let canvas_schema = spec.root["components"]["schemas"]["CanvasNewRequest"].clone();
    let err = verify_object_drift(
        &spec,
        "POST",
        "/v1/canvas/new",
        &canvas_schema,
        &canvas_sample,
    )
    .unwrap_err();
    assert!(
        err.contains("omission parity mismatch for 'width'"),
        "got: {err}"
    );

    let text_sample = json!({"x": 0, "y": 0, "text": "HI", "scale": 1});
    let orig_text = spec.root["components"]["schemas"]["DrawTextRequest"].clone();
    assert!(verify_object_drift(&spec, "POST", "/v1/draw/text", &orig_text, &text_sample).is_ok());
    spec.root["components"]["schemas"]["DrawTextRequest"]["properties"]["scale"]["maximum"] =
        json!(17);
    let text_schema = spec.root["components"]["schemas"]["DrawTextRequest"].clone();
    let err = verify_object_drift(&spec, "POST", "/v1/draw/text", &text_schema, &text_sample)
        .unwrap_err();
    assert!(err.contains("rejected bound scale=17"), "got: {err}");

    let paste_sample = json!({"at": {"x": 2, "y": 2}, "width": 3, "height": 3, "alpha": true});
    let orig_paste = spec.root["components"]["schemas"]["SelectionPasteRequest"].clone();
    assert!(
        verify_object_drift(
            &spec,
            "POST",
            "/v1/selection/paste",
            &orig_paste,
            &paste_sample
        )
        .is_ok()
    );
    let mut paste_schema = orig_paste;
    paste_schema
        .as_object_mut()
        .unwrap()
        .remove("dependentRequired");
    let err = verify_object_drift(
        &spec,
        "POST",
        "/v1/selection/paste",
        &paste_schema,
        &paste_sample,
    )
    .unwrap_err();
    assert!(err.contains("omission parity mismatch"), "got: {err}");

    let stroke_sample = json!({"tool": "pencil", "points": [{"x": 1, "y": 1}]});
    let orig_stroke = spec.root["components"]["schemas"]["DrawStrokeRequest"].clone();
    assert!(
        verify_object_drift(
            &spec,
            "POST",
            "/v1/draw/stroke",
            &orig_stroke,
            &stroke_sample
        )
        .is_ok()
    );
    let mut stroke_schema = orig_stroke;
    stroke_schema["properties"]["points"]
        .as_object_mut()
        .unwrap()
        .remove("maxItems");
    let err = verify_object_drift(
        &spec,
        "POST",
        "/v1/draw/stroke",
        &stroke_schema,
        &stroke_sample,
    )
    .unwrap_err();
    assert!(err.contains("points[len=10001]"), "got: {err}");
}

#[test]
fn parity_helpers_catch_presence_and_response_regressions_with_positive_controls() {
    let spec = parse_openapi_spec(OPENAPI_YAML).unwrap();

    let canvas_sample = json!({"width": 12, "height": 8, "fill": "#FFFFFFFF"});
    let canvas_op = spec.operations[&("POST".to_owned(), "/v1/canvas/new".to_owned())].clone();
    assert!(
        verify_request_presence("POST", "/v1/canvas/new", &canvas_op, Some(&canvas_sample)).is_ok()
    );
    let mut no_req = canvas_op;
    no_req.request_schema = None;
    let err = verify_request_presence("POST", "/v1/canvas/new", &no_req, Some(&canvas_sample))
        .unwrap_err();
    assert!(err.contains("without a YAML request schema"), "got: {err}");

    let meta_op = spec.operations[&("GET".to_owned(), "/v1/meta".to_owned())].clone();
    assert!(verify_response_against_schema(&spec, &meta_op, "GET", "/v1/meta", b"").is_ok());
    let mut bad_meta = meta_op;
    bad_meta.response_200_content_type = Some("text/plain".to_owned());
    let err = verify_response_against_schema(&spec, &bad_meta, "GET", "/v1/meta", b"").unwrap_err();
    assert!(err.contains("media type mismatch"), "got: {err}");

    let yaml_op = spec.operations[&("GET".to_owned(), "/openapi.yaml".to_owned())].clone();
    assert!(verify_response_against_schema(&spec, &yaml_op, "GET", "/openapi.yaml", b"").is_ok());
    let mut no_yaml_schema = yaml_op;
    no_yaml_schema.response_200_schema = None;
    let err = verify_response_against_schema(&spec, &no_yaml_schema, "GET", "/openapi.yaml", b"")
        .unwrap_err();
    assert!(err.contains("missing 200 YAML schema"), "got: {err}");

    let png_op = spec.operations[&("GET".to_owned(), "/v1/canvas/png".to_owned())].clone();
    assert!(verify_response_against_schema(&spec, &png_op, "GET", "/v1/canvas/png", b"").is_ok());
    let mut bad_png = png_op;
    bad_png.response_200_schema = Some(json!({"type": "integer"}));
    let err =
        verify_response_against_schema(&spec, &bad_png, "GET", "/v1/canvas/png", b"").unwrap_err();
    assert!(
        err.contains("PNG 200 schema must be string with format binary"),
        "got: {err}"
    );
}

#[test]
fn real_cli_round_trip_drives_in_process_api_server() {
    let spec = parse_openapi_spec(OPENAPI_YAML).unwrap();
    let dir = temp_dir("cli-real-server");
    let session_path: PathBuf = dir.join("session.json");
    let export_png = dir.join("exported.png");
    let saved_png = dir.join("saved.png");

    let (server, bridge) = ApiServerHandle::start(ApiConfig {
        session_path: Some(session_path.clone()),
        write_session_file: true,
        repaint_waker: None,
    })
    .unwrap();
    let token = server.session().token.clone();

    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let final_png = Arc::new(Mutex::new(Vec::new()));
    let final_png_ref = Arc::clone(&final_png);
    let ui_thread = thread::spawn(move || {
        let mut state = PaintAppState::with_canvas(Canvas::new(4, 4, Color::WHITE).unwrap());
        while !stop_flag.load(Ordering::Acquire) {
            bridge.drain(&mut state);
            thread::sleep(Duration::from_millis(2));
        }
        bridge.drain(&mut state);
        *final_png_ref.lock().unwrap() = state.canvas.to_png_bytes().unwrap();
    });
    let mut cleanup = RoundTripCleanup {
        stop,
        ui_thread: Some(ui_thread),
        server: Some(server),
        dir,
    };

    let (session_str, export_str, saved_str) = (
        session_path.display().to_string(),
        export_png.display().to_string(),
        saved_png.display().to_string(),
    );
    for (method, path, cmd_args) in round_trip_steps(&saved_str) {
        let mut full = vec!["--session", &session_str, "--token", &token, "--json"];
        full.extend(cmd_args);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = crust_cli::run(&owned_args(&full), &mut out, &mut err);
        assert_eq!(
            code,
            0,
            "{method} {path}: {}",
            String::from_utf8_lossy(&err)
        );
        let json: Value = serde_json::from_slice(&out).unwrap();
        let schema = spec.operations[&(method.to_owned(), path.to_owned())]
            .response_200_schema
            .as_ref()
            .unwrap();
        validate_value(
            &spec.root,
            schema,
            &json,
            &format!("round-trip {method} {path}"),
        )
        .unwrap();
    }

    let (mut out, mut err) = (Vec::new(), Vec::new());
    let png_args = owned_args(&[
        "--session",
        &session_str,
        "--token",
        &token,
        "canvas",
        "png",
        "--out",
        &export_str,
    ]);
    assert_eq!(crust_cli::run(&png_args, &mut out, &mut err), 0);

    cleanup.stop.store(true, Ordering::Release);
    cleanup.ui_thread.take().unwrap().join().unwrap();
    drop(cleanup.server.take());

    let live_png = final_png.lock().unwrap().clone();
    assert_eq!(fs::read(&export_png).unwrap(), live_png);
    assert_eq!(fs::read(&saved_png).unwrap(), live_png);
}
