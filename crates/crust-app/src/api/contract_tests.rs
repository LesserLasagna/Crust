//! YAML-derived `OpenAPI` contract parity tests covering `crust-cli` encoding,
//! schema validation, real `crust-app` route decoding, and an in-process round-trip.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crust_core::{Canvas, Color, Point, SelectionRect};
use serde_json::{Map, Value, json};

use super::handlers::{
    OPENAPI_YAML, RouteDispatch, execute_command, resolve_route, update_check_to_response,
};
use super::openapi_validator::{
    OpenApiSpec, OperationContract, parse_openapi_spec, resolve_schema, validate_value,
};
use super::{ApiConfig, ApiServerHandle};
use crate::api::tests::temp_dir;
use crate::state::{ActiveSelection, PaintAppState, PointerButton};
use crate::updates::UpdateCheckState;

enum SampleSource {
    Cli(&'static [&'static str]),
    CliOwned(Vec<String>),
    ServerOnly {
        method: &'static str,
        path: &'static str,
    },
}

struct SampleFixtures {
    open: String,
    place: String,
    save: String,
}

fn owned_args(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}

fn meta_and_canvas_samples(f: &SampleFixtures) -> Vec<(&'static str, &'static str, SampleSource)> {
    let srv = |method, path| SampleSource::ServerOnly { method, path };
    let cli = SampleSource::Cli;
    vec![
        ("GET", "/openapi.yaml", srv("GET", "/openapi.yaml")),
        ("GET", "/v1/meta", srv("GET", "/v1/meta")),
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
}

fn verify_object_drift(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    schema: &Value,
    sample: &Value,
) {
    let (Some(obj), Some(base_map)) = (schema.as_object(), sample.as_object()) else {
        return;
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
        );
    }

    if let Some(required) = obj.get("required").and_then(Value::as_array) {
        for field in required.iter().filter_map(Value::as_str) {
            let mut bad = base_map.clone();
            bad.remove(field);
            assert_rejected(spec, method, path, schema, &Value::Object(bad), field);
        }
    }

    if let Some(props) = obj.get("properties").and_then(Value::as_object) {
        verify_property_enums_and_bounds(spec, method, path, schema, props, base_map);
    }
}

fn assert_rejected(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    schema: &Value,
    val: &Value,
    label: &str,
) {
    assert!(
        validate_value(&spec.root, schema, val, "$").is_err(),
        "{method} {path} yaml accepted {label}"
    );
    let raw = serde_json::to_vec(val).unwrap();
    assert!(
        resolve_route(method, path, &raw).is_err(),
        "{method} {path} server accepted {label}"
    );
}

fn verify_property_enums_and_bounds(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    parent_schema: &Value,
    props: &Map<String, Value>,
    base_map: &Map<String, Value>,
) {
    for (name, prop_ref) in props {
        let prop = resolve_schema(&spec.root, prop_ref).unwrap();
        if let Some(values) = prop.get("enum").and_then(Value::as_array) {
            for val in values {
                let mut ok = base_map.clone();
                ok.insert(name.clone(), val.clone());
                let ok_val = Value::Object(ok);
                validate_value(&spec.root, parent_schema, &ok_val, "$").unwrap();
                let raw = serde_json::to_vec(&ok_val).unwrap();
                assert!(
                    resolve_route(method, path, &raw).is_ok(),
                    "{method} {path} rejected {name}={val}"
                );
            }
            let mut bad = base_map.clone();
            bad.insert(name.clone(), json!("__invalid_enum__"));
            assert_rejected(spec, method, path, parent_schema, &Value::Object(bad), name);
        }
        verify_numeric_bounds(spec, method, path, parent_schema, name, prop, base_map);
    }
}

fn verify_numeric_bounds(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    parent_schema: &Value,
    name: &str,
    prop: &Value,
    base_map: &Map<String, Value>,
) {
    if !base_map.contains_key(name) {
        return;
    }
    let kind = prop.get("type").and_then(Value::as_str);
    let mut bad_vals = Vec::new();
    if kind == Some("integer") {
        if let Some(min) = prop.get("minimum").and_then(Value::as_i64) {
            bad_vals.push(json!(min - 1));
        }
        if let Some(max) = prop.get("maximum").and_then(Value::as_i64) {
            bad_vals.push(json!(max + 1));
        }
    } else if kind == Some("number") {
        if let Some(min) = prop.get("minimum").and_then(Value::as_f64) {
            bad_vals.push(json!(min - 1.0));
        }
        if let Some(max) = prop.get("maximum").and_then(Value::as_f64) {
            bad_vals.push(json!(max + 1.0));
        }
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
        );
    }
}

fn verify_response_against_schema(
    spec: &OpenApiSpec,
    contract: &OperationContract,
    method: &str,
    path: &str,
    raw_body: &[u8],
) {
    let body_bytes = if raw_body.is_empty() { b"{}" } else { raw_body };
    match resolve_route(method, path, body_bytes).unwrap() {
        RouteDispatch::OpenApiYaml => {
            assert_eq!(
                contract.response_200_content_type.as_deref(),
                Some("application/yaml")
            );
        }
        RouteDispatch::UpdatesCheck => {
            let schema = contract.response_200_schema.as_ref().unwrap();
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
                let json: Value = serde_json::from_slice(&resp.body).unwrap();
                validate_value(&spec.root, schema, &json, &format!("{method} {path} 200")).unwrap();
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
            if contract.response_200_content_type.as_deref() == Some("application/json") {
                let schema = contract.response_200_schema.as_ref().unwrap();
                let json: Value = serde_json::from_slice(&resp.body).unwrap();
                validate_value(&spec.root, schema, &json, &format!("{method} {path} 200")).unwrap();
            }
        }
    }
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

fn verify_request_drift(
    spec: &OpenApiSpec,
    method: &str,
    path: &str,
    req_schema: &Value,
    body_val: &Value,
    checked_drift: &mut BTreeSet<(String, String)>,
) {
    let resolved = resolve_schema(&spec.root, req_schema).unwrap();
    let key = (method.to_owned(), path.to_owned());
    if let Some(branches) = resolved.get("oneOf").and_then(Value::as_array) {
        let matching = branches
            .iter()
            .find(|branch| validate_value(&spec.root, branch, body_val, "$").is_ok())
            .unwrap_or_else(|| panic!("{method} {path} matched no oneOf branch"));
        let branch_schema = resolve_schema(&spec.root, matching).unwrap();
        verify_object_drift(spec, method, path, branch_schema, body_val);
        if checked_drift.insert(key) && path == "/v1/view/zoom" {
            assert_rejected(
                spec,
                method,
                path,
                req_schema,
                &json!({"factor": 2.0, "step": "in"}),
                "both oneOf branches",
            );
        }
    } else if checked_drift.insert(key) {
        verify_object_drift(spec, method, path, resolved, body_val);
    }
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

    let dir = temp_dir("contract-parity");
    let fixtures = write_fixture_pngs(&dir);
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
        covered.insert(key.clone());

        let (method, path, body_opt) = match source {
            SampleSource::ServerOnly { method, path } => (method, path, None),
            SampleSource::Cli(args) => {
                let encoded = crust_cli::encode_live_request(&owned_args(args))
                    .unwrap()
                    .expect("live");
                assert_eq!(
                    (encoded.method, encoded.path),
                    (expected_method, expected_path)
                );
                (encoded.method, encoded.path, encoded.body)
            }
            SampleSource::CliOwned(args) => {
                let encoded = crust_cli::encode_live_request(&args)
                    .unwrap()
                    .expect("live");
                assert_eq!(
                    (encoded.method, encoded.path),
                    (expected_method, expected_path)
                );
                (encoded.method, encoded.path, encoded.body)
            }
        };

        verify_method_mismatch(method, path);
        let raw_bytes = body_opt
            .as_ref()
            .map_or_else(Vec::new, |v| serde_json::to_vec(v).unwrap());
        if let Some(req_schema) = &contract.request_schema {
            if let Some(body_val) = &body_opt {
                validate_value(
                    &spec.root,
                    req_schema,
                    body_val,
                    &format!("{method} {path} req"),
                )
                .unwrap();
                verify_request_drift(
                    &spec,
                    method,
                    path,
                    req_schema,
                    body_val,
                    &mut checked_drift,
                );
            } else {
                assert!(!contract.request_required, "{method} {path} requires body");
            }
        }
        verify_response_against_schema(&spec, contract, method, path, &raw_bytes);
    }

    let yaml_ops: BTreeSet<(String, String)> = spec.operations.keys().cloned().collect();
    assert_eq!(
        covered, yaml_ops,
        "sample table must cover every YAML operation 1:1"
    );
    let _ = fs::remove_dir_all(&dir);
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

    let (session_str, export_str, saved_str) = (
        session_path.display().to_string(),
        export_png.display().to_string(),
        saved_png.display().to_string(),
    );
    for (method, path, cmd_args) in round_trip_steps(&saved_str) {
        let mut full = vec!["--session", &session_str, "--json"];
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
        "canvas",
        "png",
        "--out",
        &export_str,
    ]);
    assert_eq!(crust_cli::run(&png_args, &mut out, &mut err), 0);

    stop.store(true, Ordering::Release);
    ui_thread.join().unwrap();
    drop(server);

    let live_png = final_png.lock().unwrap().clone();
    assert_eq!(fs::read(&export_png).unwrap(), live_png);
    assert_eq!(fs::read(&saved_png).unwrap(), live_png);
    let _ = fs::remove_dir_all(&dir);
}
