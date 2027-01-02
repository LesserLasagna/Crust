//! Unit and integration tests for `crust-api`.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crust_core::Canvas;
use serde_json::{Value, json};
use uuid::Uuid;

use super::handlers::{execute_command, parse_route};
use super::{ApiConfig, ApiServerHandle};
use crate::app::PaintApp;
use crate::state::PaintAppState;

struct RawHttpResponse {
    status: u16,
    content_type: String,
    body: Vec<u8>,
}

pub(super) fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("crust-api-test-{label}-{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn send_raw_http(base_url: &str, raw_request: &[u8]) -> RawHttpResponse {
    let addr = base_url.strip_prefix("http://").unwrap_or(base_url);
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(raw_request).unwrap();
    stream.flush().unwrap();

    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();

    let sep = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP header separator");
    let header_str = std::str::from_utf8(&buf[..sep]).unwrap();
    let body = buf[sep + 4..].to_vec();

    let mut lines = header_str.lines();
    let status_line = lines.next().unwrap();
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let mut content_type = String::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-type")
        {
            content_type = v.trim().to_owned();
        }
    }
    RawHttpResponse {
        status,
        content_type,
        body,
    }
}

fn http_call(
    base_url: &str,
    method: &str,
    path: &str,
    token: Option<&str>,
    json_body: Option<&Value>,
) -> RawHttpResponse {
    let body_bytes = json_body.map_or_default(|v| serde_json::to_vec(v).unwrap());
    let auth_hdr = token.map_or_default(|t| format!("Authorization: Bearer {t}\r\n"));
    let len_hdr = if json_body.is_some() || method == "POST" {
        format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body_bytes.len()
        )
    } else {
        String::new()
    };
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth_hdr}{len_hdr}Connection: close\r\n\r\n"
    );
    let mut wire = head.into_bytes();
    wire.extend_from_slice(&body_bytes);
    send_raw_http(base_url, &wire)
}

fn parse_json_body(resp: &RawHttpResponse) -> Value {
    serde_json::from_slice(&resp.body).unwrap_or_else(|e| {
        panic!(
            "invalid JSON (status {}): {e}: {}",
            resp.status,
            String::from_utf8_lossy(&resp.body)
        )
    })
}

struct TestServer {
    server: ApiServerHandle,
    url: String,
    token: String,
    stop: Arc<AtomicBool>,
    pump: Option<thread::JoinHandle<()>>,
}

impl TestServer {
    fn start(repaint_waker: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let (server, bridge) = ApiServerHandle::start(ApiConfig {
            session_path: None,
            write_session_file: false,
            repaint_waker,
        })
        .unwrap();
        let url = server.session().url.clone();
        let token = server.session().token.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let pump = thread::spawn(move || {
            let mut state = PaintAppState::new();
            while !stop_flag.load(Ordering::Acquire) {
                bridge.drain(&mut state);
                thread::sleep(Duration::from_millis(2));
            }
            bridge.drain(&mut state);
        });
        Self {
            server,
            url,
            token,
            stop,
            pump: Some(pump),
        }
    }

    fn stop_bridge(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(pump) = self.pump.take() {
            pump.join().unwrap();
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop_bridge();
        self.server.shutdown();
    }
}

#[test]
fn session_file_lifecycle_and_unix_permissions() {
    let dir = temp_dir("session");
    let session_path = dir.join("crust").join("session.json");
    let (mut server, _bridge) = ApiServerHandle::start(ApiConfig {
        session_path: Some(session_path.clone()),
        write_session_file: true,
        repaint_waker: None,
    })
    .unwrap();

    assert!(session_path.exists());
    let contents: Value = serde_json::from_slice(&fs::read(&session_path).unwrap()).unwrap();
    assert_eq!(contents["url"], server.session().url);
    assert_eq!(contents["token"], server.session().token);
    assert_eq!(contents["pid"], u64::from(std::process::id()));
    assert_eq!(server.session().token.len(), 64);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&session_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    server.shutdown();
    assert!(!session_path.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn openapi_yaml_unauthenticated_and_bearer_auth_matrix() {
    let srv = TestServer::start(None);
    let (url, token) = (srv.url.as_str(), srv.token.as_str());

    let yaml = http_call(url, "GET", "/openapi.yaml", None, None);
    assert_eq!(yaml.status, 200);
    assert!(yaml.content_type.contains("application/yaml"));
    assert!(String::from_utf8_lossy(&yaml.body).contains("openapi: 3.1.0"));

    let wrong_method_yaml = http_call(url, "POST", "/openapi.yaml", None, None);
    assert_eq!(wrong_method_yaml.status, 405);

    let no_auth = http_call(url, "GET", "/v1/health", None, None);
    assert_eq!(no_auth.status, 401);

    let bad_scheme = send_raw_http(
        url,
        b"GET /v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Basic abc\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(bad_scheme.status, 401);

    let wrong_token = http_call(url, "GET", "/v1/health", Some("deadbeef"), None);
    assert_eq!(wrong_token.status, 401);

    let health = http_call(url, "GET", "/v1/health", Some(token), None);
    assert_eq!(health.status, 200);
    let health_json = parse_json_body(&health);
    assert_eq!(health_json["ok"], true);
    assert_eq!(health_json["pid"], u64::from(std::process::id()));

    let wrong_method_health = http_call(url, "POST", "/v1/health", Some(token), None);
    assert_eq!(wrong_method_health.status, 405);

    let unknown = http_call(url, "GET", "/v1/nonexistent", Some(token), None);
    assert_eq!(unknown.status, 404);
}

#[test]
fn oversized_body_malformed_json_and_validation_rejections() {
    let mut srv = TestServer::start(None);
    let url = srv.url.clone();
    let token = srv.token.clone();

    let oversized = send_raw_http(
        &url,
        format!(
            "POST /v1/canvas/new HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 2000000\r\nConnection: close\r\n\r\n"
        )
        .as_bytes(),
    );
    assert_eq!(oversized.status, 413);

    let malformed = send_raw_http(
        &url,
        format!(
            "POST /v1/canvas/new HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 4\r\nConnection: close\r\n\r\n{{bad"
        )
        .as_bytes(),
    );
    assert_eq!(malformed.status, 400);

    let bad_dims = http_call(
        &url,
        "POST",
        "/v1/canvas/new",
        Some(&token),
        Some(&json!({"width": 0, "height": 10})),
    );
    assert_eq!(bad_dims.status, 422);

    let unknown_field = http_call(
        &url,
        "POST",
        "/v1/canvas/new",
        Some(&token),
        Some(&json!({"width": 10, "height": 10, "extra": 1})),
    );
    assert_eq!(unknown_field.status, 422);

    let bad_hex = http_call(
        &url,
        "POST",
        "/v1/canvas/new",
        Some(&token),
        Some(&json!({"width": 10, "height": 10, "fill": "#ZZZZZZ"})),
    );
    assert_eq!(bad_hex.status, 422);

    let plus_hex = http_call(
        &url,
        "POST",
        "/v1/canvas/new",
        Some(&token),
        Some(&json!({"width": 10, "height": 10, "fill": "#+1+2+3"})),
    );
    assert_eq!(plus_hex.status, 422);

    let huge_header = format!(
        "GET /v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Pad: {}\r\n\r\n",
        "A".repeat(20_000)
    );
    assert_eq!(send_raw_http(&url, huge_header.as_bytes()).status, 413);

    let bad_zoom = http_call(
        &url,
        "POST",
        "/v1/view/zoom",
        Some(&token),
        Some(&json!({"factor": 2.0, "step": "in"})),
    );
    assert_eq!(bad_zoom.status, 422);

    let missing_file = http_call(
        &url,
        "POST",
        "/v1/canvas/open",
        Some(&token),
        Some(&json!({"path": "/tmp/crust-definitely-does-not-exist-12345.png"})),
    );
    assert_eq!(missing_file.status, 404);

    let state = http_call(&url, "GET", "/v1/state", Some(&token), None);
    assert_eq!(state.status, 200);
    let state_json = parse_json_body(&state);
    assert_eq!(state_json["width"], 800);
    assert_eq!(state_json["height"], 600);
    assert_eq!(state_json["dirty"], false);

    srv.stop_bridge();

    // Bridge is now dropped; live requests should fail cleanly with 503.
    let closed = http_call(&url, "GET", "/v1/state", Some(&token), None);
    assert_eq!(closed.status, 503);
}

#[test]
fn zoom_and_empty_body_validation_regressions() {
    let srv = TestServer::start(None);
    let (url, token) = (srv.url.as_str(), srv.token.as_str());

    let empty_zoom = http_call(url, "POST", "/v1/view/zoom", Some(token), Some(&json!({})));
    assert_eq!(empty_zoom.status, 422);

    let zoom_oob = http_call(
        url,
        "POST",
        "/v1/view/zoom",
        Some(token),
        Some(&json!({"factor": 99.0})),
    );
    assert_eq!(zoom_oob.status, 422);
    assert!(
        parse_json_body(&zoom_oob)["message"]
            .as_str()
            .unwrap()
            .contains("0.25..=16.0")
    );

    let empty_required = http_call(url, "POST", "/v1/draw/stroke", Some(token), None);
    assert_eq!(empty_required.status, 400);

    let set_sel = http_call(
        url,
        "POST",
        "/v1/selection/set",
        Some(token),
        Some(&json!({"x": 0, "y": 0, "width": 4, "height": 4})),
    );
    assert_eq!(set_sel.status, 200);
    let empty_optional = http_call(url, "POST", "/v1/selection/commit", Some(token), None);
    assert_eq!(empty_optional.status, 200);
}

#[test]
fn live_loopback_canvas_and_drawing_roundtrip() {
    let dir = temp_dir("draw-roundtrip");
    let png_path = dir.join("roundtrip.png");
    let waker_hits = Arc::new(AtomicUsize::new(0));
    let waker_ref = Arc::clone(&waker_hits);
    let srv = TestServer::start(Some(Arc::new(move || {
        waker_ref.fetch_add(1, Ordering::Relaxed);
    })));
    let (url, token) = (srv.url.as_str(), srv.token.as_str());

    let meta = http_call(url, "GET", "/v1/meta", Some(token), None);
    assert_eq!(meta.status, 200);
    assert_eq!(parse_json_body(&meta)["license"], "MIT");

    let new_res = http_call(
        url,
        "POST",
        "/v1/canvas/new",
        Some(token),
        Some(&json!({"width": 24, "height": 16, "fill": "#102030"})),
    );
    assert_eq!(new_res.status, 200);
    assert_eq!(parse_json_body(&new_res)["state"]["width"], 24);

    let png_res = http_call(url, "GET", "/v1/canvas/png", Some(token), None);
    assert_eq!(png_res.status, 200);
    assert_eq!(png_res.content_type, "image/png");
    let decoded = Canvas::from_png_bytes(&png_res.body).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (24, 16));

    let stroke = http_call(
        url,
        "POST",
        "/v1/draw/stroke",
        Some(token),
        Some(
            &json!({"tool": "pencil", "color": "#FF0000", "size": 2, "points": [{"x": 1, "y": 1}, {"x": 4, "y": 4}]}),
        ),
    );
    assert_eq!(stroke.status, 200);
    assert_eq!(parse_json_body(&stroke)["state"]["dirty"], true);

    for (path, body) in [
        (
            "/v1/draw/shape",
            json!({"kind": "rect", "from": {"x": 6, "y": 2}, "to": {"x": 12, "y": 8}, "color": "#00FF00", "fill_mode": "both", "fill_color": "#004400"}),
        ),
        (
            "/v1/draw/shape",
            json!({"kind": "ellipse", "from": {"x": 1, "y": 8}, "to": {"x": 5, "y": 12}, "color": "#FFFF00", "fill_mode": "filled"}),
        ),
        (
            "/v1/draw/shape",
            json!({"kind": "line", "from": {"x": 0, "y": 0}, "to": {"x": 3, "y": 3}, "color": "#FFFFFF"}),
        ),
        ("/v1/draw/fill", json!({"x": 0, "y": 0, "color": "#0000FF"})),
        (
            "/v1/draw/text",
            json!({"x": 1, "y": 1, "text": "A", "scale": 1, "color": "#FFFFFF"}),
        ),
    ] {
        assert_eq!(
            http_call(url, "POST", path, Some(token), Some(&body)).status,
            200
        );
    }

    let picker = http_call(
        url,
        "POST",
        "/v1/draw/eyedropper",
        Some(token),
        Some(&json!({"x": 0, "y": 0, "slot": "primary"})),
    );
    assert_eq!(picker.status, 200);
    assert_eq!(parse_json_body(&picker)["color"], "#0000FF");

    for (path, body) in [
        (
            "/v1/canvas/save",
            json!({"path": png_path.display().to_string()}),
        ),
        ("/v1/canvas/clear", json!({"fill": "#112233"})),
        (
            "/v1/canvas/open",
            json!({"path": png_path.display().to_string()}),
        ),
    ] {
        assert_eq!(
            http_call(url, "POST", path, Some(token), Some(&body)).status,
            200
        );
    }

    assert!(waker_hits.load(Ordering::Relaxed) >= 8);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn live_loopback_selection_and_transform_roundtrip() {
    let srv = TestServer::start(None);
    let (url, token) = (srv.url.as_str(), srv.token.as_str());

    for (path, body) in [
        (
            "/v1/canvas/new",
            Some(json!({"width": 20, "height": 16, "fill": "#102030"})),
        ),
        (
            "/v1/selection/set",
            Some(json!({"x": 0, "y": 0, "width": 6, "height": 6})),
        ),
        ("/v1/selection/cancel", None),
        (
            "/v1/selection/set",
            Some(json!({"x": 0, "y": 0, "width": 6, "height": 6})),
        ),
        ("/v1/selection/delete", None),
        (
            "/v1/selection/set",
            Some(json!({"x": 0, "y": 0, "width": 6, "height": 6})),
        ),
        ("/v1/selection/move", Some(json!({"dx": 2, "dy": 1}))),
        (
            "/v1/transform",
            Some(json!({"operation": "flip_horizontal", "target": "selection"})),
        ),
        ("/v1/selection/copy", None),
        ("/v1/selection/commit", None),
        ("/v1/selection/paste", Some(json!({"at": {"x": 3, "y": 3}}))),
        ("/v1/selection/cut", None),
        (
            "/v1/selection/set",
            Some(json!({"x": 2, "y": 2, "width": 10, "height": 8})),
        ),
        ("/v1/selection/crop", None),
    ] {
        assert_eq!(
            http_call(url, "POST", path, Some(token), body.as_ref()).status,
            200,
            "failed route {path}"
        );
    }

    let rot = http_call(
        url,
        "POST",
        "/v1/transform",
        Some(token),
        Some(&json!({"operation": "rotate_90_cw", "target": "canvas"})),
    );
    assert_eq!(rot.status, 200);
    assert_eq!(parse_json_body(&rot)["state"]["width"], 8);
    assert_eq!(parse_json_body(&rot)["state"]["height"], 10);

    assert_eq!(
        http_call(
            url,
            "POST",
            "/v1/selection/paste",
            Some(token),
            Some(&json!({"at": {"x": 500, "y": 500}})),
        )
        .status,
        422
    );
    assert_eq!(
        http_call(
            url,
            "POST",
            "/v1/selection/set",
            Some(token),
            Some(&json!({"x": 0, "y": 0, "width": 2, "height": 2})),
        )
        .status,
        200
    );
    assert_eq!(
        http_call(
            url,
            "POST",
            "/v1/selection/move",
            Some(token),
            Some(&json!({"dx": 500, "dy": 500})),
        )
        .status,
        200
    );
    assert_eq!(
        http_call(url, "POST", "/v1/selection/crop", Some(token), None).status,
        422
    );
}

#[test]
fn live_loopback_resize_history_and_zoom_roundtrip() {
    let srv = TestServer::start(None);
    let (url, token) = (srv.url.as_str(), srv.token.as_str());

    assert_eq!(
        http_call(url, "POST", "/v1/history/undo", Some(token), None).status,
        422
    );
    assert_eq!(
        http_call(
            url,
            "POST",
            "/v1/canvas/resize",
            Some(token),
            Some(&json!({"width": 12, "height": 12, "mode": "stretch"})),
        )
        .status,
        200
    );
    for (path, body) in [
        ("/v1/history/undo", Some(json!({"steps": 1}))),
        ("/v1/history/redo", Some(json!({"steps": 1}))),
        ("/v1/view/zoom", Some(json!({"step": "in"}))),
        ("/v1/view/zoom", Some(json!({"step": "out"}))),
        ("/v1/view/zoom", Some(json!({"factor": 4.0}))),
    ] {
        assert_eq!(
            http_call(url, "POST", path, Some(token), body.as_ref()).status,
            200,
            "failed route {path}"
        );
    }
    let reset = http_call(
        url,
        "POST",
        "/v1/view/zoom",
        Some(token),
        Some(&json!({"step": "reset"})),
    );
    assert_eq!(reset.status, 200);
    assert!((parse_json_body(&reset)["zoom"].as_f64().unwrap() - 1.0).abs() < f64::EPSILON);
}

#[test]
fn paint_app_live_render_ui_integrates_api_requests() {
    let ctx = egui::Context::default();
    let mut app = PaintApp::new_with_ctx(&ctx);
    let dir = temp_dir("ui-live");
    let session_path = dir.join("session.json");
    let session = app
        .start_api_server(
            &ctx,
            ApiConfig {
                session_path: Some(session_path.clone()),
                write_session_file: true,
                repaint_waker: None,
            },
        )
        .unwrap()
        .clone();
    assert!(session_path.exists());

    let url = session.url.clone();
    let token = session.token;
    let done = Arc::new(AtomicBool::new(false));
    let done_clone = Arc::clone(&done);
    let client = thread::spawn(move || {
        let res = http_call(
            &url,
            "POST",
            "/v1/draw/stroke",
            Some(&token),
            Some(
                &json!({"tool": "pencil", "color": "#FF0000", "size": 3, "points": [{"x": 10, "y": 10}]}),
            ),
        );
        done_clone.store(true, Ordering::Release);
        res
    });

    let deadline = Instant::now() + Duration::from_secs(3);
    while !done.load(Ordering::Acquire) && Instant::now() < deadline {
        let raw = egui::RawInput::default();
        let mut output = ctx.run_ui(raw, |ui| {
            app.render_ui(ui);
        });
        output.textures_delta.clear();
        thread::sleep(Duration::from_millis(5));
    }

    let res = client.join().unwrap();
    assert_eq!(res.status, 200);
    assert_eq!(parse_json_body(&res)["state"]["dirty"], true);

    drop(app);
    assert!(!session_path.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn api_resize_budget_rejection_preserves_pending_edits() {
    use crust_core::{Color, Point, ResizeMode, SelectionBuffer, SelectionRect, Tool};

    use super::schema::ApiCommand;
    use crate::state::{ActiveSelection, FloatingSelection, PointerButton};

    let mut state = PaintAppState::with_canvas(Canvas::new(16, 16, Color::WHITE).unwrap());
    state.set_tool(Tool::Text);
    state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
    state.set_text_entry_text("pending");
    let bounds = SelectionRect::new(2, 2, 4, 4).unwrap();
    let patch = SelectionBuffer::from_rgba(4, 4, [255, 0, 0, 255].repeat(16)).unwrap();
    state.selection = Some(ActiveSelection {
        bounds,
        floating: Some(FloatingSelection {
            origin_snapshot: None,
            patch,
            offset: Point::new(2, 2),
            action: "Paste",
            composite_alpha: false,
        }),
    });
    let before_rgba = state.canvas.as_rgba().to_vec();
    let before_dirty = state.canvas.is_dirty();
    let before_undo = state.history.undo_len();

    for mode in [ResizeMode::Crop, ResizeMode::Stretch] {
        let resp = super::handlers::execute_command(
            &mut state,
            ApiCommand::Op(crust_core::PaintOperation::CanvasResize(
                crust_core::CanvasResizeSpec {
                    width: 4097,
                    height: 4096,
                    mode,
                    fill: None,
                },
            )),
        );
        assert_eq!(resp.status, 422);
        let body: Value = serde_json::from_slice(&resp.body).unwrap();
        assert_eq!(body["code"], "resize_failed");
        assert!(state.text_entry.is_some());
        assert!(
            state
                .selection
                .as_ref()
                .is_some_and(|s| s.bounds == bounds && s.floating.is_some())
        );
        assert_eq!((state.canvas.width(), state.canvas.height()), (16, 16));
        assert_eq!(state.canvas.as_rgba(), before_rgba.as_slice());
        assert_eq!(state.canvas.is_dirty(), before_dirty);
        assert_eq!(state.history.undo_len(), before_undo);
    }
}

#[test]
fn startup_texture_recovery_never_replaces_an_api_created_document() {
    let prefs = crate::preferences::UserPreferences {
        default_canvas_width: 3000,
        default_canvas_height: 10,
        ..Default::default()
    };

    // Control: the untouched startup canvas shrinks to the renderer limit.
    let mut untouched = PaintAppState::with_preferences(prefs.clone());
    assert_eq!(untouched.canvas.width(), 3000);
    untouched.set_max_texture_side(Some(1024));
    assert_eq!(
        (untouched.canvas.width(), untouched.canvas.height()),
        (1024, 10)
    );

    // A document created through the API before the limit is known is kept as is.
    let mut state = PaintAppState::with_preferences(prefs);
    let command =
        parse_route("POST", "/v1/canvas/new", br#"{"width": 2000, "height": 8}"#).unwrap();
    assert_eq!(execute_command(&mut state, command).status, 200);
    state.set_max_texture_side(Some(1024));
    assert_eq!((state.canvas.width(), state.canvas.height()), (2000, 8));
}

#[test]
fn api_stroke_that_never_reaches_the_canvas_records_no_history() {
    let mut state =
        PaintAppState::with_canvas(Canvas::new(8, 8, crust_core::Color::WHITE).unwrap());
    let stroke = |state: &mut PaintAppState, body: &[u8]| {
        let command = parse_route("POST", "/v1/draw/stroke", body).unwrap();
        execute_command(state, command).status
    };
    let inside =
        br##"{"tool": "pencil", "color": "#FF0000", "size": 1, "points": [{"x": 1, "y": 1}]}"##;
    let outside = br##"{"tool": "pencil", "color": "#FF0000", "size": 1, "points": [{"x": -50, "y": -50}, {"x": -40, "y": -50}]}"##;

    assert_eq!(stroke(&mut state, inside), 200);
    assert!(state.undo());
    assert_eq!((state.history.undo_len(), state.history.redo_len()), (0, 1));

    // Nothing is painted, so the redo state survives and no undo state appears.
    assert_eq!(stroke(&mut state, outside), 200);
    assert_eq!((state.history.undo_len(), state.history.redo_len()), (0, 1));

    // A stroke entering the canvas is recorded once.
    let entering = br##"{"tool": "pencil", "color": "#FF0000", "size": 1, "points": [{"x": -5, "y": 2}, {"x": 3, "y": 2}]}"##;
    assert_eq!(stroke(&mut state, entering), 200);
    assert_eq!((state.history.undo_len(), state.history.redo_len()), (1, 0));

    // Near-edge segment truly grazing (0, 0) records a pre-stroke snapshot.
    let mut edge_state =
        PaintAppState::with_canvas(Canvas::new(16, 16, crust_core::Color::WHITE).unwrap());
    let edge_blank = edge_state.canvas.clone();
    let near_edge = br##"{"tool": "pencil", "color": "#FF0000", "size": 1, "points": [{"x": -11, "y": 0}, {"x": 12, "y": -1}]}"##;
    assert_eq!(stroke(&mut edge_state, near_edge), 200);
    assert_ne!(edge_state.canvas, edge_blank);
    assert_eq!(edge_state.history.undo_len(), 1);
    assert!(edge_state.undo());
    assert_eq!(edge_state.canvas, edge_blank);

    // `(-13, 0) -> (10, -2)` misses the canvas under true unclipped Bresenham phase.
    let misses_edge = br##"{"tool": "pencil", "color": "#FF0000", "size": 1, "points": [{"x": -13, "y": 0}, {"x": 10, "y": -2}]}"##;
    assert_eq!(stroke(&mut edge_state, misses_edge), 200);
    assert_eq!(edge_state.canvas, edge_blank);
    assert_eq!(edge_state.history.undo_len(), 0);
}

#[test]
fn canvas_place_floating_and_cancel_with_alpha() {
    let dir = std::env::temp_dir().join(format!("crust-api-place-float-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut overlay = Canvas::new(3, 2, crust_core::Color::TRANSPARENT).unwrap();
    assert!(overlay.set_pixel(1, 0, crust_core::Color::RED));
    let overlay_path = dir.join("overlay.png");
    overlay.save_png(&overlay_path).unwrap();

    let mut state =
        PaintAppState::with_canvas(Canvas::new(2, 2, crust_core::Color::WHITE).unwrap());

    // Missing file returns 404 without mutating state
    let missing_body = serde_json::to_vec(&serde_json::json!({
        "path": dir.join("missing.png").display().to_string(),
    }))
    .unwrap();
    let missing_cmd = parse_route("POST", "/v1/canvas/place", &missing_body).unwrap();
    assert_eq!(execute_command(&mut state, missing_cmd).status, 404);
    assert_eq!((state.canvas.width(), state.canvas.height()), (2, 2));
    assert!(state.selection.is_none());

    // Floating placement auto-expands canvas and previews alpha over white
    let place_body = serde_json::to_vec(&serde_json::json!({
        "path": overlay_path.display().to_string(),
        "at": {"x": 0, "y": 0},
        "commit": false,
    }))
    .unwrap();
    let place_cmd = parse_route("POST", "/v1/canvas/place", &place_body).unwrap();
    assert_eq!(execute_command(&mut state, place_cmd).status, 200);
    assert_eq!((state.canvas.width(), state.canvas.height()), (3, 2));
    assert!(state.selection.is_some());
    assert_eq!(state.history.undo_len(), 0);
    let preview = state.display_rgba().to_vec();
    let preview_canvas = Canvas::from_rgba(3, 2, preview).unwrap();
    assert_eq!(
        preview_canvas.get_pixel(0, 0),
        Some(crust_core::Color::WHITE)
    );
    assert_eq!(preview_canvas.get_pixel(1, 0), Some(crust_core::Color::RED));

    // Cancel restores pre-expand 2x2 canvas
    state.cancel_selection_or_drag();
    assert_eq!((state.canvas.width(), state.canvas.height()), (2, 2));
    assert!(state.selection.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn canvas_place_commit_single_undo_with_alpha() {
    let dir = std::env::temp_dir().join(format!("crust-api-place-commit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut overlay = Canvas::new(3, 2, crust_core::Color::TRANSPARENT).unwrap();
    assert!(overlay.set_pixel(1, 0, crust_core::Color::RED));
    assert!(overlay.set_pixel(2, 1, crust_core::Color::rgba(0, 0, 255, 128)));
    let overlay_path = dir.join("overlay.png");
    overlay.save_png(&overlay_path).unwrap();

    let mut state =
        PaintAppState::with_canvas(Canvas::new(2, 2, crust_core::Color::WHITE).unwrap());

    let commit_body = serde_json::to_vec(&serde_json::json!({
        "path": overlay_path.display().to_string(),
        "at": {"x": 0, "y": 0},
        "commit": true,
    }))
    .unwrap();
    let commit_cmd = parse_route("POST", "/v1/canvas/place", &commit_body).unwrap();
    assert_eq!(execute_command(&mut state, commit_cmd).status, 200);
    assert!(state.selection.is_none());
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(state.canvas.get_pixel(0, 0), Some(crust_core::Color::WHITE));
    assert_eq!(state.canvas.get_pixel(1, 0), Some(crust_core::Color::RED));
    let blended = state.canvas.get_pixel(2, 1).unwrap();
    assert_eq!((blended.a, blended.b), (255, 255));
    assert!((126..=128).contains(&blended.r));

    assert!(state.undo());
    assert_eq!((state.canvas.width(), state.canvas.height()), (2, 2));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn selection_resize_and_paste_scale_alpha_roundtrip() {
    let mut canvas = Canvas::new(8, 8, crust_core::Color::WHITE).unwrap();
    assert!(canvas.set_pixel(1, 1, crust_core::Color::RED));
    assert!(canvas.set_pixel(2, 1, crust_core::Color::TRANSPARENT));
    let mut state = PaintAppState::with_canvas(canvas);

    // No active selection -> 422
    let no_sel = parse_route("POST", "/v1/selection/resize", br#"{"width":4,"height":4}"#).unwrap();
    assert_eq!(execute_command(&mut state, no_sel).status, 422);

    // Select 2x1 and resize to 4x2 (lifts stationary selection)
    let set_cmd = parse_route(
        "POST",
        "/v1/selection/set",
        br#"{"x":1,"y":1,"width":2,"height":1}"#,
    )
    .unwrap();
    assert_eq!(execute_command(&mut state, set_cmd).status, 200);
    let resize_cmd =
        parse_route("POST", "/v1/selection/resize", br#"{"width":4,"height":2}"#).unwrap();
    assert_eq!(execute_command(&mut state, resize_cmd).status, 200);
    let floating = state
        .selection
        .as_ref()
        .and_then(|s| s.floating.as_ref())
        .unwrap();
    assert_eq!((floating.patch.width(), floating.patch.height()), (4, 2));

    // Copy and paste scaled with alpha: true over painted pixel
    let copy_cmd = parse_route("POST", "/v1/selection/copy", b"{}").unwrap();
    assert_eq!(execute_command(&mut state, copy_cmd).status, 200);
    assert!(state.canvas.set_pixel(5, 5, crust_core::Color::BLUE));

    // Single width or height without its pair is rejected with 400 invalid_params
    // (including when alpha is also invalid).
    for body in [
        br#"{"width":2}"#.as_slice(),
        br#"{"height":2}"#.as_slice(),
        br#"{"width":2,"alpha":"true"}"#.as_slice(),
        br#"{"height":2,"alpha":"true"}"#.as_slice(),
    ] {
        let err = parse_route("POST", "/v1/selection/paste", body)
            .unwrap_err()
            .into_response();
        assert_eq!(err.status, 400);
        let payload: Value = serde_json::from_slice(&err.body).unwrap();
        assert_eq!(payload["code"], "invalid_params");
    }

    // Invalid lone dimensions preserve 422 validation_error precedence
    for body in [br#"{"width":0}"#.as_slice(), br#"{"height":0}"#.as_slice()] {
        let err = parse_route("POST", "/v1/selection/paste", body)
            .unwrap_err()
            .into_response();
        assert_eq!(err.status, 422);
        let payload: Value = serde_json::from_slice(&err.body).unwrap();
        assert_eq!(payload["code"], "validation_error");
    }

    let paste_cmd = parse_route(
        "POST",
        "/v1/selection/paste",
        br#"{"at":{"x":4,"y":5},"width":2,"height":1,"alpha":true}"#,
    )
    .unwrap();
    assert_eq!(execute_command(&mut state, paste_cmd).status, 200);
    let commit_cmd = parse_route("POST", "/v1/selection/commit", b"{}").unwrap();
    assert_eq!(execute_command(&mut state, commit_cmd).status, 200);
    // (4,5) gets RED; (5,5) had TRANSPARENT pasted with alpha=true so BLUE is preserved
    assert_eq!(state.canvas.get_pixel(4, 5), Some(crust_core::Color::RED));
    assert_eq!(state.canvas.get_pixel(5, 5), Some(crust_core::Color::BLUE));
}

#[test]
fn draw_text_with_align_and_outline_and_validation() {
    let mut state =
        PaintAppState::with_canvas(Canvas::new(48, 28, crust_core::Color::WHITE).unwrap());

    // Invalid align or outline_width > 8 rejected without mutating state
    assert!(
        parse_route(
            "POST",
            "/v1/draw/text",
            br#"{"x":6,"y":4,"text":"HI","align":"justify"}"#,
        )
        .is_err()
    );
    assert!(
        parse_route(
            "POST",
            "/v1/draw/text",
            br#"{"x":6,"y":4,"text":"HI","outline_width":9}"#,
        )
        .is_err()
    );
    assert_eq!(state.history.undo_len(), 0);

    let cmd = parse_route(
        "POST",
        "/v1/draw/text",
        br##"{"x":6,"y":4,"text":"I\nWWW","scale":1,"color":"#FF0000","align":"center","outline_width":2,"outline_color":"#000000"}"##,
    )
    .unwrap();
    assert_eq!(execute_command(&mut state, cmd).status, 200);
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(state.canvas.get_pixel(13, 4), Some(crust_core::Color::RED));
    assert_eq!(
        state.canvas.get_pixel(13, 2),
        Some(crust_core::Color::BLACK)
    );
}

#[test]
fn draw_stroke_brush_tips_state_reflection_and_openapi_parity() {
    use crust_core::{BrushTip, Color, Point, StrokeStyle};

    let mut state = PaintAppState::with_canvas(Canvas::new(16, 16, Color::WHITE).unwrap());

    // Default state reports brush_tip = "round"
    let initial = execute_command(&mut state, parse_route("GET", "/v1/state", b"").unwrap());
    assert_eq!(initial.status, 200);
    let initial_json: Value = serde_json::from_slice(&initial.body).unwrap();
    assert_eq!(initial_json["brush_tip"], "round");

    // Invalid tip rejected with 422 without mutating canvas, history, or brush_tip
    let bad = parse_route(
        "POST",
        "/v1/draw/stroke",
        br##"{"tool":"pencil","color":"#FF0000","size":5,"tip":"star","points":[{"x":8,"y":8}]}"##,
    )
    .unwrap_err();
    assert_eq!(bad.into_response().status, 422);
    assert_eq!(state.history.undo_len(), 0);
    assert_eq!(state.brush_tip(), BrushTip::Round);

    // Every valid BrushTip matches crust-core rasterization and updates GET /v1/state
    for tip in BrushTip::ALL {
        let mut s = PaintAppState::with_canvas(Canvas::new(16, 16, Color::WHITE).unwrap());
        let body = serde_json::to_vec(&json!({
            "tool": "pencil",
            "color": "#000000",
            "size": 5,
            "tip": tip.as_str(),
            "points": [{"x": 8, "y": 8}]
        }))
        .unwrap();
        let cmd = parse_route("POST", "/v1/draw/stroke", &body).unwrap();
        let resp = execute_command(&mut s, cmd);
        assert_eq!(resp.status, 200);
        let resp_json: Value = serde_json::from_slice(&resp.body).unwrap();
        assert_eq!(resp_json["state"]["brush_tip"], tip.as_str());

        let mut expected = Canvas::new(16, 16, Color::WHITE).unwrap();
        expected.draw_brush_stamp_styled(
            Point::new(8, 8),
            Color::BLACK,
            StrokeStyle::new(5, false).with_tip(tip),
        );
        assert_eq!(s.canvas.as_rgba(), expected.as_rgba(), "tip={tip:?}");
        assert_eq!(s.brush_tip(), tip);
    }

    // OpenAPI schema defines BrushTip, DrawStrokeRequest.tip, and StateResponse.brush_tip
    let spec = super::handlers::OPENAPI_YAML;
    assert!(spec.contains("BrushTip:"));
    assert!(spec.contains("enum: [round, square, pixel_1px, diamond, dither]"));
    assert!(spec.contains("- brush_tip"));
    assert!(spec.contains("$ref: \"#/components/schemas/BrushTip\""));
}

#[cfg(unix)]
mod session_dir_privacy {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::{ApiConfig, ApiServerHandle, temp_dir};

    #[test]
    fn server_start_refuses_symlinked_session_directory() {
        let base = temp_dir("symlink-session");
        let real_dir = base.join("real");
        fs::create_dir_all(&real_dir).unwrap();
        fs::set_permissions(&real_dir, fs::Permissions::from_mode(0o755)).unwrap();

        let link_dir = base.join("crust");
        symlink(&real_dir, &link_dir).unwrap();

        let res = ApiServerHandle::start(ApiConfig {
            session_path: Some(link_dir.join("session.json")),
            write_session_file: true,
            repaint_waker: None,
        });
        assert!(
            res.is_err(),
            "expected server start to refuse symlinked directory"
        );
        assert!(!real_dir.join("session.json").exists());
        assert_eq!(
            fs::symlink_metadata(&real_dir)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn server_start_restricts_plain_session_directory_to_0700() {
        let base = temp_dir("plain-session");
        let session_dir = base.join("crust");
        fs::create_dir_all(&session_dir).unwrap();
        fs::set_permissions(&session_dir, fs::Permissions::from_mode(0o755)).unwrap();
        let session_path = session_dir.join("session.json");

        let (server, _bridge) = ApiServerHandle::start(ApiConfig {
            session_path: Some(session_path.clone()),
            write_session_file: true,
            repaint_waker: None,
        })
        .unwrap();

        assert_eq!(
            fs::symlink_metadata(&session_dir)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            fs::symlink_metadata(&session_path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );

        drop(server);
        assert!(!session_path.exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn fallback_session_path_resolution_and_base_dir_privacy() {
        use std::ffi::OsStr;

        // XDG_RUNTIME_DIR wins when non-empty; empty/unset falls back to /tmp/crust-runtime-<uid>
        assert_eq!(
            super::super::resolve_session_path(Some(OsStr::new("/run/user/42")), Some(42)),
            Some(std::path::PathBuf::from("/run/user/42/crust/session.json"))
        );
        assert_eq!(
            super::super::resolve_session_path(None, Some(1000)),
            Some(std::path::PathBuf::from(
                "/tmp/crust-runtime-1000/crust/session.json"
            ))
        );
        assert_eq!(
            super::super::resolve_session_path(Some(OsStr::new("")), Some(1000)),
            Some(std::path::PathBuf::from(
                "/tmp/crust-runtime-1000/crust/session.json"
            ))
        );
        assert_eq!(super::super::resolve_session_path(None, None), None);

        // Symlinked crust-runtime-<uid> base is refused without touching target permissions
        let base = temp_dir("fallback-base");
        let real_target = base.join("real-target");
        fs::create_dir_all(&real_target).unwrap();
        fs::set_permissions(&real_target, fs::Permissions::from_mode(0o755)).unwrap();
        let runtime_link = base.join("crust-runtime-1000");
        symlink(&real_target, &runtime_link).unwrap();
        let session_path = runtime_link.join("crust").join("session.json");
        assert!(
            ApiServerHandle::start(ApiConfig {
                session_path: Some(session_path),
                write_session_file: true,
                repaint_waker: None,
            })
            .is_err()
        );
        assert_eq!(
            fs::symlink_metadata(&real_target)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );

        // Plain crust-runtime-<uid> base is restricted to 0700 alongside crust/ (0700) & session.json (0600)
        let plain_runtime = base.join("crust-runtime-2000");
        fs::create_dir_all(&plain_runtime).unwrap();
        fs::set_permissions(&plain_runtime, fs::Permissions::from_mode(0o755)).unwrap();
        let ok_session = plain_runtime.join("crust").join("session.json");
        let (server, _bridge) = ApiServerHandle::start(ApiConfig {
            session_path: Some(ok_session.clone()),
            write_session_file: true,
            repaint_waker: None,
        })
        .unwrap();
        assert_eq!(
            fs::symlink_metadata(&plain_runtime)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        drop(server);
        assert!(!ok_session.exists());
        let _ = fs::remove_dir_all(&base);
    }
}

fn build_api_parity_reference(overlay: &Canvas, expand_overlay: &Canvas) -> Canvas {
    use crust_core::{
        BrushTip, Color, DEFAULT_PRIMARY_COLOR, DEFAULT_SECONDARY_COLOR, FillMode, Point,
        ShapeKind, ShapeParams, StrokeStyle, StrokeTool, TextAlign, TextStyle, font_size_for_scale,
    };

    let (primary, secondary) = (DEFAULT_PRIMARY_COLOR, DEFAULT_SECONDARY_COLOR);
    let mut canvas = Canvas::new(32, 24, secondary).unwrap();
    let diamond = StrokeStyle::new(3, false).with_tip(BrushTip::Diamond);
    canvas.draw_stroke(
        &[Point::new(2, 2), Point::new(10, 4), Point::new(10, 12)],
        StrokeTool::Pencil.default_color(primary, secondary),
        diamond,
    );
    let round = StrokeStyle::new(2, false);
    canvas.draw_stroke(
        &[Point::new(8, 4), Point::new(12, 4)],
        StrokeTool::Eraser.default_color(primary, secondary),
        round,
    );
    for (kind, start, end, thickness, fill_mode, fg, bg) in [
        (
            ShapeKind::Line,
            (1, 18),
            (20, 22),
            2,
            FillMode::Outline,
            None,
            None,
        ),
        (
            ShapeKind::Rect,
            (14, 2),
            (28, 12),
            2,
            FillMode::Outline,
            Some(Color::RED),
            None,
        ),
        (
            ShapeKind::Rect,
            (2, 8),
            (9, 16),
            1,
            FillMode::Filled,
            Some(Color::GREEN),
            None,
        ),
        (
            ShapeKind::Rect,
            (16, 4),
            (26, 10),
            1,
            FillMode::Both,
            None,
            None,
        ),
        (
            ShapeKind::Ellipse,
            (4, 10),
            (22, 22),
            2,
            FillMode::Both,
            Some(Color::BLUE),
            Some(Color::YELLOW),
        ),
    ] {
        let from = Point::new(start.0, start.1);
        let to = Point::new(end.0, end.1);
        canvas.draw_shape(ShapeParams::resolve(
            kind, from, to, thickness, fill_mode, fg, bg, primary, secondary,
        ));
    }
    let style = TextStyle {
        color: primary,
        font_size: font_size_for_scale(2),
        align: TextAlign::Center,
        outline_width: 1,
        outline_color: primary,
    };
    let _ = canvas.draw_text_styled(Point::new(16, 12), "HI\nOK", style);
    canvas
        .place_canvas(overlay, Point::new(24, 16), secondary)
        .unwrap();
    canvas
        .place_canvas(expand_overlay, Point::new(2, 2), secondary)
        .unwrap();
    canvas
}

#[test]
fn live_api_matches_core_and_headless_byte_for_byte() {
    let dir = temp_dir("core-parity");
    let overlay_path = dir.join("overlay.png");
    let expand_path = dir.join("expand.png");
    let overlay = Canvas::new(12, 10, crust_core::Color::rgba(255, 0, 128, 128)).unwrap();
    overlay.save_png(&overlay_path).unwrap();
    let expand_overlay = Canvas::new(36, 28, crust_core::Color::rgba(0, 128, 255, 64)).unwrap();
    expand_overlay.save_png(&expand_path).unwrap();
    let reference = build_api_parity_reference(&overlay, &expand_overlay);

    let mut state = PaintAppState::default();
    let requests = [
        ("/v1/canvas/new", json!({"width": 32, "height": 24})),
        (
            "/v1/draw/stroke",
            json!({"tool": "pencil", "size": 3, "tip": "diamond", "points": [{"x": 2, "y": 2}, {"x": 10, "y": 4}, {"x": 10, "y": 12}]}),
        ),
        (
            "/v1/draw/stroke",
            json!({"tool": "eraser", "size": 2, "points": [{"x": 8, "y": 4}, {"x": 12, "y": 4}]}),
        ),
        (
            "/v1/draw/shape",
            json!({"kind": "line", "from": {"x": 1, "y": 18}, "to": {"x": 20, "y": 22}, "thickness": 2}),
        ),
        (
            "/v1/draw/shape",
            json!({"kind": "rect", "from": {"x": 14, "y": 2}, "to": {"x": 28, "y": 12}, "color": "#FF0000", "fill_mode": "outline", "thickness": 2}),
        ),
        (
            "/v1/draw/shape",
            json!({"kind": "rect", "from": {"x": 2, "y": 8}, "to": {"x": 9, "y": 16}, "color": "#00FF00", "fill_mode": "filled"}),
        ),
        (
            "/v1/draw/shape",
            json!({"kind": "rect", "from": {"x": 16, "y": 4}, "to": {"x": 26, "y": 10}, "fill_mode": "both"}),
        ),
        (
            "/v1/draw/shape",
            json!({"kind": "ellipse", "from": {"x": 4, "y": 10}, "to": {"x": 22, "y": 22}, "color": "#0000FF", "fill_color": "#FFFF00", "fill_mode": "both", "thickness": 2}),
        ),
        (
            "/v1/draw/text",
            json!({"x": 16, "y": 12, "text": "HI\nOK", "scale": 2, "align": "center", "outline_width": 1}),
        ),
        (
            "/v1/canvas/place",
            json!({"path": overlay_path.to_string_lossy(), "at": {"x": 24, "y": 16}, "commit": true}),
        ),
        (
            "/v1/canvas/place",
            json!({"path": expand_path.to_string_lossy(), "at": {"x": 2, "y": 2}, "commit": true}),
        ),
    ];

    for (path, body) in requests {
        let bytes = serde_json::to_vec(&body).unwrap();
        let cmd = parse_route("POST", path, &bytes).unwrap();
        let resp = execute_command(&mut state, cmd);
        assert_eq!(
            resp.status,
            200,
            "path={path} body={}",
            String::from_utf8_lossy(&resp.body)
        );
    }

    assert_eq!(
        state.canvas.to_png_bytes().unwrap(),
        reference.to_png_bytes().unwrap()
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn http_canvas_new_and_open_clear_active_drags_and_make_releases_noop() {
    use crust_core::{Color, Point, SelectionRect, Tool};

    use crate::state::{
        ActiveSelection, CanvasResizeDrag, PointerButton, ResizeHandle, SelectionResizeHandle,
        WebFileIntent,
    };

    let seed = |state: &mut PaintAppState| {
        state.set_tool(Tool::Pencil);
        state.begin_stroke(Point::new(0, 0), PointerButton::Primary);
        state.end_stroke();
        state.begin_stroke(Point::new(1, 1), PointerButton::Primary);
        state.end_stroke();
        assert!(state.undo());
        assert!(state.history_flash.is_some());
        state.selection = Some(ActiveSelection {
            bounds: SelectionRect {
                x: 0,
                y: 0,
                width: 2,
                height: 2,
            },
            floating: None,
        });
        state.begin_selection_resize(SelectionResizeHandle::SouthEast);
        state.update_selection_resize(4.0, 4.0, false);
        state.resize_drag = Some(CanvasResizeDrag {
            handle: ResizeHandle::BottomRight,
            preview_width: 30,
            preview_height: 24,
        });
        state.startup_canvas_pending_limit_check = true;
    };

    let assert_replaced = |state: &mut PaintAppState, expected_gen: u64, w: u32, h: u32| {
        assert_eq!(state.document_generation, expected_gen);
        assert!(state.resize_drag.is_none());
        assert!(state.selection_resize_drag.is_none());
        assert!(state.history_flash.is_none());
        assert!(!state.startup_canvas_pending_limit_check);
        assert_eq!(
            state.take_web_intent(),
            Some(WebFileIntent::ClearRetainedHandle)
        );
        state.commit_canvas_resize();
        state.commit_selection_resize();
        assert_eq!((state.canvas.width(), state.canvas.height()), (w, h));
    };

    let mut state = PaintAppState::with_canvas(Canvas::new(8, 8, Color::WHITE).unwrap());
    seed(&mut state);
    let gen0 = state.document_generation;
    let new_body = serde_json::to_vec(&json!({"width": 11, "height": 7})).unwrap();
    let new_resp = execute_command(
        &mut state,
        parse_route("POST", "/v1/canvas/new", &new_body).unwrap(),
    );
    assert_eq!(new_resp.status, 200);
    assert_replaced(&mut state, gen0 + 1, 11, 7);

    let dir = temp_dir("replace-doc");
    let png_path = dir.join("opened.png");
    fs::write(
        &png_path,
        Canvas::new(9, 6, Color::BLUE)
            .unwrap()
            .to_png_bytes()
            .unwrap(),
    )
    .unwrap();
    seed(&mut state);
    let gen1 = state.document_generation;
    let open_body = serde_json::to_vec(&json!({"path": png_path.to_string_lossy()})).unwrap();
    let open_resp = execute_command(
        &mut state,
        parse_route("POST", "/v1/canvas/open", &open_body).unwrap(),
    );
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(open_resp.status, 200);
    assert_replaced(&mut state, gen1 + 1, 9, 6);
}
