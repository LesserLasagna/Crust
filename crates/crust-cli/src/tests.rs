//! Unit and integration tests for `crust-cli` parser, live HTTP client, and headless mode.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use crust_core::Canvas;
use serde_json::{Value, json};

use crate::live::{check_updates_at_url, encode_base64, parse_release_update_json};
use crate::run;

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "crust-cli-test-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn invoke(args: &[&str]) -> (u8, String, String) {
    let owned: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run(&owned, &mut out, &mut err);
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[derive(Debug, Clone)]
struct RecordedCall {
    method: String,
    path: String,
    auth: Option<String>,
    body: String,
}

fn spawn_mock_api(
    max_requests: usize,
    status: &str,
    content_type: &str,
    response_body: Vec<u8>,
) -> (
    String,
    Arc<Mutex<Vec<RecordedCall>>>,
    thread::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let log = Arc::new(Mutex::new(Vec::new()));
    let log_ref = Arc::clone(&log);
    let status_owned = status.to_owned();
    let ct_owned = content_type.to_owned();

    let handle = thread::spawn(move || {
        for _ in 0..max_requests {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0_u8; 4096];
            let mut header_end = None;
            let mut content_len = 0_usize;

            loop {
                let n = stream.read(&mut chunk).unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                if header_end.is_none()
                    && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    header_end = Some(pos + 4);
                    let hdr = std::str::from_utf8(&buf[..pos]).unwrap();
                    for line in hdr.lines() {
                        if let Some((k, v)) = line.split_once(':')
                            && k.trim().eq_ignore_ascii_case("content-length")
                        {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                if let Some(end) = header_end
                    && buf.len() >= end + content_len
                {
                    break;
                }
            }

            let sep = header_end.unwrap_or(buf.len());
            let hdr_str = String::from_utf8_lossy(&buf[..sep]);
            let mut lines = hdr_str.lines();
            let first = lines.next().unwrap_or_default();
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or_default().to_owned();
            let path = parts.next().unwrap_or_default().to_owned();
            let mut auth = None;
            for line in lines {
                if let Some((k, v)) = line.split_once(':')
                    && k.trim().eq_ignore_ascii_case("authorization")
                {
                    auth = Some(v.trim().to_owned());
                }
            }
            let body = String::from_utf8_lossy(&buf[sep..]).into_owned();
            log_ref.lock().unwrap().push(RecordedCall {
                method,
                path,
                auth,
                body,
            });

            let resp_head = format!(
                "HTTP/1.1 {status_owned}\r\nContent-Type: {ct_owned}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response_body.len()
            );
            stream.write_all(resp_head.as_bytes()).unwrap();
            stream.write_all(&response_body).unwrap();
            stream.flush().unwrap();
        }
    });

    (url, log, handle)
}

#[test]
fn help_flag_and_usage_errors_return_deterministic_exit_codes() {
    let (code, out, err) = invoke(&["--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("Usage: crust-cli"));
    assert_eq!(err, "");

    let bad_invocations: &[&[&str]] = &[
        &[],
        &["bogus"],
        &["canvas"],
        &["canvas", "new", "--width", "0", "--height", "10"],
        &[
            "canvas", "new", "--width", "10", "--height", "10", "--fill", "#XYZ123",
        ],
        &[
            "canvas", "new", "--width", "10", "--height", "10", "--fill", "#+1+2+3",
        ],
        &[
            "canvas", "resize", "--width", "10", "--height", "10", "--mode", "bad",
        ],
        &["draw", "stroke", "--tool", "pencil"],
        &[
            "draw", "shape", "--kind", "hex", "--from", "0,0", "--to", "2,2",
        ],
        &["draw", "text", "--x", "1", "--y", "1", "--text", ""],
        &["select", "move", "--dx", "1"],
        &["transform", "warp"],
        &["history", "undo", "--steps", "0"],
        &["view", "zoom", "--factor", "99"],
        &["view", "zoom", "--factor", "2.0", "--step", "in"],
        &["--file", "a.png", "--url", "http://127.0.0.1:9999", "state"],
    ];

    for args in bad_invocations {
        let (bad_code, bad_out, bad_err) = invoke(args);
        assert_eq!(bad_code, 2, "expected exit 2 for {args:?}");
        assert!(bad_out.is_empty(), "expected empty stdout for {args:?}");
        assert!(
            bad_err.contains("crust-cli:"),
            "expected diagnostic for {args:?}"
        );
    }
}

#[test]
fn offline_version_and_openapi_emit_expected_outputs() {
    let (code, out, err) = invoke(&["version", "--json"]);
    assert_eq!(code, 0, "{err}");
    let meta: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(meta["license"], "MIT");
    assert!(meta["wiki_url"].as_str().unwrap().ends_with("/wiki"));
    assert!(
        meta["releases_url"]
            .as_str()
            .unwrap()
            .ends_with("/releases")
    );

    let (yml_code, yml_out, _) = invoke(&["openapi"]);
    assert_eq!(yml_code, 0);
    assert!(yml_out.contains("openapi: 3.1.0"));

    let (yml_json_code, yml_json_out, _) = invoke(&["openapi", "--json"]);
    assert_eq!(yml_json_code, 0);
    let parsed: Value = serde_json::from_str(&yml_json_out).unwrap();
    assert_eq!(parsed["openapi"], "3.1.0");
    assert!(parsed["yaml"].as_str().unwrap().contains("/v1/health"));
}

#[test]
fn headless_file_mode_draw_and_eyedropper_roundtrip() {
    let dir = temp_dir("headless-draw");
    let png = dir.join("work.png");
    let png_s = png.display().to_string();

    let (c1, out1, err1) = invoke(&[
        "--file", &png_s, "--json", "canvas", "new", "--width", "24", "--height", "16", "--fill",
        "#102030",
    ]);
    assert_eq!(c1, 0, "{err1}");
    assert_eq!(
        serde_json::from_str::<Value>(&out1).unwrap()["state"]["width"],
        24
    );

    for cmd in [
        vec![
            "--file", &png_s, "--json", "draw", "stroke", "--tool", "pencil", "--color", "#FF0000",
            "--size", "2", "--points", "1,1;4,4",
        ],
        vec![
            "--file",
            &png_s,
            "--json",
            "draw",
            "shape",
            "--kind",
            "rect",
            "--from",
            "6,2",
            "--to",
            "12,8",
            "--color",
            "#00FF00",
            "--fill-mode",
            "both",
            "--fill-color",
            "#004400",
        ],
        vec![
            "--file",
            &png_s,
            "--json",
            "draw",
            "shape",
            "--kind",
            "ellipse",
            "--from",
            "1,9",
            "--to",
            "5,14",
            "--color",
            "#FFFF00",
            "--fill-mode",
            "filled",
        ],
        vec![
            "--file", &png_s, "--json", "draw", "shape", "--kind", "line", "--from", "0,0", "--to",
            "2,2", "--color", "#FFFFFF",
        ],
        vec![
            "--file", &png_s, "--json", "draw", "fill", "--x", "15", "--y", "10", "--color",
            "#0000FF",
        ],
        vec![
            "--file", &png_s, "--json", "draw", "text", "--x", "2", "--y", "2", "--text", "HI",
            "--scale", "1", "--color", "#FFFFFF",
        ],
    ] {
        let (code, _, err) = invoke(&cmd);
        assert_eq!(code, 0, "failed {cmd:?}: {err}");
    }

    let (ep_code, ep_out, ep_err) = invoke(&[
        "--file",
        &png_s,
        "--json",
        "draw",
        "eyedropper",
        "--x",
        "15",
        "--y",
        "10",
        "--slot",
        "primary",
    ]);
    assert_eq!(ep_code, 0, "{ep_err}");
    assert_eq!(
        serde_json::from_str::<Value>(&ep_out).unwrap()["color"],
        "#0000FF"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_file_mode_resize_transform_export_and_guards() {
    let dir = temp_dir("headless-ops");
    let png = dir.join("work.png");
    let exported = dir.join("export.png");
    let copied = dir.join("copy.png");
    let png_s = png.display().to_string();
    assert_eq!(
        invoke(&[
            "--file", &png_s, "canvas", "new", "--width", "24", "--height", "16"
        ])
        .0,
        0
    );

    let (tr_code, tr_out, tr_err) =
        invoke(&["--file", &png_s, "--json", "transform", "rotate_90_cw"]);
    assert_eq!(tr_code, 0, "{tr_err}");
    let tr_json: Value = serde_json::from_str(&tr_out).unwrap();
    assert_eq!(tr_json["state"]["width"], 16);
    assert_eq!(tr_json["state"]["height"], 24);

    assert_eq!(
        invoke(&[
            "--file", &png_s, "--json", "canvas", "resize", "--width", "12", "--height", "12",
            "--mode", "stretch",
        ])
        .0,
        0
    );
    let (st_code, st_out, _) = invoke(&["--file", &png_s, "--json", "state"]);
    assert_eq!(st_code, 0);
    assert_eq!(serde_json::from_str::<Value>(&st_out).unwrap()["width"], 12);

    let (b64_code, b64_out, _) = invoke(&["--file", &png_s, "--json", "canvas", "png"]);
    assert_eq!(b64_code, 0);
    assert_ne!(
        serde_json::from_str::<Value>(&b64_out).unwrap()["png_base64"]
            .as_str()
            .unwrap(),
        ""
    );

    let exp_s = exported.display().to_string();
    let copy_s = copied.display().to_string();
    assert_eq!(
        invoke(&["--file", &png_s, "canvas", "png", "--out", &exp_s]).0,
        0
    );
    assert_eq!(
        invoke(&["--file", &png_s, "canvas", "save", "--path", &copy_s]).0,
        0
    );
    let loaded = Canvas::load_png(&exported).unwrap();
    assert_eq!((loaded.width(), loaded.height()), (12, 12));
    assert_eq!(
        invoke(&["--file", &png_s, "canvas", "clear", "--fill", "#112233"]).0,
        0
    );
    assert_eq!(
        invoke(&["--file", &png_s, "canvas", "open", "--path", &copy_s]).0,
        0
    );

    for live_only in [
        vec!["--file", &png_s, "health"],
        vec!["--file", &png_s, "history", "undo"],
        vec![
            "--file", &png_s, "select", "set", "--x", "0", "--y", "0", "--width", "2", "--height",
            "2",
        ],
        vec!["--file", &png_s, "view", "zoom", "--step", "in"],
        vec![
            "--file",
            &png_s,
            "transform",
            "invert_colors",
            "--target",
            "selection",
        ],
    ] {
        assert_eq!(invoke(&live_only).0, 1, "expected exit 1 for {live_only:?}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn live_mode_executes_routes_with_session_discovery() {
    let dir = temp_dir("live");
    let session_path = dir.join("session.json");
    let ok_payload = serde_json::to_vec(&json!({
        "ok": true,
        "message": "done",
        "state": {"width": 16, "height": 16, "dirty": true}
    }))
    .unwrap();

    let (url, calls, handle) = spawn_mock_api(14, "200 OK", "application/json", ok_payload);
    fs::write(
        &session_path,
        serde_json::to_vec(&json!({"url": url, "token": "secret-tok", "pid": 123})).unwrap(),
    )
    .unwrap();
    let sess_s = session_path.display().to_string();

    let commands: &[&[&str]] = &[
        &["health"],
        &["state"],
        &["update", "check"],
        &["canvas", "new", "--width", "16", "--height", "16"],
        &["canvas", "clear"],
        &[
            "draw",
            "stroke",
            "--tool",
            "pencil",
            "--points",
            "[{\"x\":1,\"y\":2},[-1,3]]",
        ],
        &[
            "draw", "shape", "--kind", "line", "--from", "0,0", "--to", "4,4",
        ],
        &["draw", "fill", "--x", "1", "--y", "1"],
        &["draw", "text", "--x", "2", "--y", "2", "--text", "ok"],
        &["draw", "eyedropper", "--x", "1", "--y", "1"],
        &[
            "select", "set", "--x", "0", "--y", "0", "--width", "4", "--height", "4",
        ],
        &["transform", "flip_horizontal"],
        &["history", "undo", "--steps", "1"],
        &["view", "zoom", "--factor", "2.0"],
    ];

    for cmd in commands {
        let mut full = vec!["--session", sess_s.as_str(), "--json"];
        full.extend_from_slice(cmd);
        let (code, out, err) = invoke(&full);
        assert_eq!(code, 0, "failed {cmd:?}: {err}");
        assert!(serde_json::from_str::<Value>(&out).is_ok());
    }

    handle.join().unwrap();
    let recorded = calls.lock().unwrap();
    assert_eq!(recorded.len(), 14);
    assert_eq!(recorded[0].method, "GET");
    assert_eq!(recorded[0].path, "/v1/health");
    assert_eq!(recorded[0].auth.as_deref(), Some("Bearer secret-tok"));
    assert_eq!(recorded[2].path, "/v1/updates/check");
    assert_eq!(recorded[5].method, "POST");
    assert!(recorded[5].body.contains("\"pencil\""));
    assert_eq!(recorded[10].path, "/v1/selection/set");
    assert_eq!(recorded[13].path, "/v1/view/zoom");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn live_mode_reports_auth_and_config_errors() {
    let err_payload = serde_json::to_vec(&json!({
        "error": "unauthorized",
        "code": "unauthorized",
        "message": "Invalid token"
    }))
    .unwrap();
    let (err_url, _, err_handle) =
        spawn_mock_api(1, "401 Unauthorized", "application/json", err_payload);
    let (fail_code, _, fail_err) = invoke(&["--url", &err_url, "--token", "wrong", "state"]);
    assert_eq!(fail_code, 1);
    assert!(fail_err.contains("HTTP 401"));
    err_handle.join().unwrap();

    let (no_tok_code, _, no_tok_err) = invoke(&["--url", "http://127.0.0.1:9999", "state"]);
    assert_eq!(no_tok_code, 1);
    assert!(no_tok_err.contains("--token"));
}

#[test]
fn update_check_and_base64_encoding_match_contract() {
    assert_eq!(encode_base64(b""), "");
    assert_eq!(encode_base64(b"f"), "Zg==");
    assert_eq!(encode_base64(&[0x66, 0x6f]), "Zm8=");
    assert_eq!(encode_base64(b"foo"), "Zm9v");

    let parsed = parse_release_update_json(
        "0.1.0",
        r#"{"tag_name":"v0.2.0","name":"Crust 0.2.0","html_url":"https://evil.example/x","body":"Notes"}"#,
    )
    .unwrap();
    assert_eq!(parsed["update_available"], true);
    assert_eq!(parsed["latest_version"], "0.2.0");
    assert_eq!(
        parsed["release_url"],
        "https://github.com/LesserLasagna/Crust/releases"
    );

    let mock_body =
        br#"{"tag_name":"v9.9.9","name":"Crust 9.9.9","html_url":"https://github.com/LesserLasagna/Crust/releases/tag/v9.9.9"}"#
            .to_vec();
    let (url, _, handle) = spawn_mock_api(1, "200 OK", "application/json", mock_body);
    let fetched = check_updates_at_url(&url).unwrap();
    assert_eq!(fetched["update_available"], true);
    assert_eq!(fetched["latest_version"], "9.9.9");
    handle.join().unwrap();
}

#[test]
fn version_flags_match_shared_release_version_and_json_command() {
    let expected = crust_core::version::release_version();
    let expected_line = format!("crust-cli {expected}\n");

    let (short_code, short_out, short_err) = invoke(&["-V"]);
    assert_eq!(short_code, 0);
    assert_eq!(short_out, expected_line);
    assert_eq!(short_err, "");

    let (long_code, long_out, long_err) = invoke(&["--version"]);
    assert_eq!(long_code, 0);
    assert_eq!(long_out, expected_line);
    assert_eq!(long_err, "");

    let (json_code, json_out, json_err) = invoke(&["version", "--json"]);
    assert_eq!(json_code, 0);
    assert_eq!(json_err, "");
    let parsed: Value = serde_json::from_str(&json_out).unwrap();
    assert_eq!(parsed["version"], expected);
}

#[test]
fn draw_text_accepts_literal_version_flag_value() {
    let dir = temp_dir("draw-text-version");
    let path = dir.join("canvas.png");
    Canvas::new(32, 32, crust_core::Color::WHITE)
        .unwrap()
        .save_png(&path)
        .unwrap();
    let path_str = path.to_str().unwrap();

    let (code, out, err) = invoke(&[
        "--file",
        path_str,
        "draw",
        "text",
        "--x",
        "1",
        "--y",
        "1",
        "--text",
        "--version",
    ]);
    assert_eq!(code, 0, "stderr: {err}");
    assert_eq!(err, "");
    assert!(
        !out.starts_with("crust-cli "),
        "literal --version text triggered version flag: {out}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn version_flag_reports_stdout_write_failure() {
    struct FailingWriter;
    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("disk full"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let args = vec!["--version".to_owned()];
    let mut out = FailingWriter;
    let mut err = Vec::new();
    let code = run(&args, &mut out, &mut err);
    assert_eq!(code, 1);
    assert!(
        String::from_utf8_lossy(&err).contains("failed writing stdout"),
        "expected stdout failure message, got: {}",
        String::from_utf8_lossy(&err)
    );
}

fn create_place_fixtures(
    tag: &str,
    target: &crust_core::Canvas,
    overlay: &crust_core::Canvas,
) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "crust-cli-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let target_path = dir.join("target.png");
    let overlay_path = dir.join("overlay.png");
    target.save_png(&target_path).unwrap();
    overlay.save_png(&overlay_path).unwrap();
    (dir, target_path, overlay_path)
}

fn run_headless_place_cmd(
    target_path: &std::path::Path,
    overlay_path: &std::path::Path,
    at: &str,
) -> (u8, Vec<u8>, Vec<u8>) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run(
        &[
            "--file".to_owned(),
            target_path.to_string_lossy().into_owned(),
            "--json".to_owned(),
            "canvas".to_owned(),
            "place".to_owned(),
            "--path".to_owned(),
            overlay_path.to_string_lossy().into_owned(),
            "--at".to_owned(),
            at.to_owned(),
        ],
        &mut out,
        &mut err,
    );
    (code, out, err)
}

#[test]
fn canvas_place_parses_and_executes_headless_with_alpha_compositing() {
    use crust_core::{Canvas, Color, Point};

    use crate::cli::{Command, parse_args};

    let target = Canvas::new(4, 4, Color::WHITE).unwrap();
    let mut overlay = Canvas::new(2, 2, Color::TRANSPARENT).unwrap();
    assert!(overlay.set_pixel(0, 0, Color::RED));
    let (dir, target_path, overlay_path) = create_place_fixtures("place", &target, &overlay);

    // Parse check with --at and --commit
    let parsed = parse_args(&[
        "canvas".to_owned(),
        "place".to_owned(),
        "--path".to_owned(),
        overlay_path.to_string_lossy().into_owned(),
        "--at".to_owned(),
        "1,2".to_owned(),
        "--commit".to_owned(),
        "--json".to_owned(),
    ])
    .unwrap();
    assert!(parsed.opts.json);
    assert!(matches!(
        parsed.command,
        Command::CanvasPlace {
            at: Some(Point { x: 1, y: 2 }),
            commit: true,
            ..
        }
    ));

    let (code, out, err) = run_headless_place_cmd(&target_path, &overlay_path, "1,2");
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let val: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(val["ok"], true);

    let updated = Canvas::load_png(&target_path).unwrap();
    assert_eq!(updated.get_pixel(1, 2), Some(Color::RED));
    assert_eq!(updated.get_pixel(2, 2), Some(Color::WHITE));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn canvas_place_off_canvas_returns_nonzero_and_leaves_target_unchanged() {
    use crust_core::{Canvas, Color};

    let target = Canvas::new(4, 4, Color::WHITE).unwrap();
    let overlay = Canvas::new(8, 8, Color::RED).unwrap();
    let (dir, target_path, overlay_path) = create_place_fixtures("place-oob", &target, &overlay);
    let before_bytes = fs::read(&target_path).unwrap();

    let (code, _out, _err) = run_headless_place_cmd(&target_path, &overlay_path, "20,20");
    assert_ne!(code, 0, "expected nonzero exit for off-canvas placement");
    assert_eq!(fs::read(&target_path).unwrap(), before_bytes);

    let _ = fs::remove_dir_all(&dir);
}

fn run_live_json(url: &str, token: &str, sub: &[&str]) -> u8 {
    let mut args = vec![
        "--url".to_owned(),
        url.to_owned(),
        "--token".to_owned(),
        token.to_owned(),
        "--json".to_owned(),
    ];
    args.extend(sub.iter().map(|s| (*s).to_owned()));
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run(&args, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    code
}

#[test]
fn select_copy_and_paste_dispatch_live_routes_and_reject_headless() {
    let ok_body = serde_json::to_vec(&serde_json::json!({
        "ok": true,
        "message": "ok",
        "state": {}
    }))
    .unwrap();
    let (url, log, handle) = spawn_mock_api(2, "200 OK", "application/json", ok_body);

    assert_eq!(run_live_json(&url, "tok-189", &["select", "copy"]), 0);
    assert_eq!(
        run_live_json(&url, "tok-189", &["select", "paste", "--at", "4,5"]),
        0
    );
    handle.join().unwrap();

    let calls = log.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].method, "POST");
    assert_eq!(calls[0].path, "/v1/selection/copy");
    assert_eq!(calls[0].auth.as_deref(), Some("Bearer tok-189"));
    assert_eq!(calls[1].method, "POST");
    assert_eq!(calls[1].path, "/v1/selection/paste");
    assert_eq!(calls[1].auth.as_deref(), Some("Bearer tok-189"));
    let paste_body: Value = serde_json::from_str(&calls[1].body).unwrap();
    drop(calls);
    assert_eq!(paste_body, serde_json::json!({"at": {"x": 4, "y": 5}}));

    // Headless mode refuses clipboard-dependent select copy / select paste cleanly
    for sub in ["copy", "paste"] {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run(
            &[
                "--file".to_owned(),
                "unused.png".to_owned(),
                "select".to_owned(),
                sub.to_owned(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 1);
    }
}

#[test]
fn select_resize_and_paste_options_dispatch_live_routes() {
    let ok_body = serde_json::to_vec(&serde_json::json!({
        "ok": true,
        "message": "ok",
        "state": {}
    }))
    .unwrap();
    let (url, log, handle) = spawn_mock_api(2, "200 OK", "application/json", ok_body);

    assert_eq!(
        run_live_json(
            &url,
            "tok-190",
            &["select", "resize", "--width", "40", "--height", "30"]
        ),
        0
    );
    assert_eq!(
        run_live_json(
            &url,
            "tok-190",
            &[
                "select", "paste", "--at", "5,6", "--width", "20", "--height", "15", "--alpha"
            ]
        ),
        0
    );
    handle.join().unwrap();

    let calls = log.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(
        (calls[0].method.as_str(), calls[0].path.as_str()),
        ("POST", "/v1/selection/resize")
    );
    let resize_body: Value = serde_json::from_str(&calls[0].body).unwrap();
    assert_eq!(resize_body, serde_json::json!({"width": 40, "height": 30}));
    assert_eq!(
        (calls[1].method.as_str(), calls[1].path.as_str()),
        ("POST", "/v1/selection/paste")
    );
    let paste_body: Value = serde_json::from_str(&calls[1].body).unwrap();
    drop(calls);
    assert_eq!(
        paste_body,
        serde_json::json!({"at": {"x": 5, "y": 6}, "width": 20, "height": 15, "alpha": true})
    );

    // Reject single --width without --height
    let mut out = Vec::new();
    let mut err = Vec::new();
    let bad_code = run(
        &[
            "select".to_owned(),
            "paste".to_owned(),
            "--width".to_owned(),
            "20".to_owned(),
        ],
        &mut out,
        &mut err,
    );
    assert_eq!(bad_code, 2);
}

#[test]
fn draw_text_align_and_outline_headless_and_live() {
    use crust_core::{Canvas, Color};

    let target = Canvas::new(48, 28, Color::WHITE).unwrap();
    let overlay = Canvas::new(1, 1, Color::WHITE).unwrap();
    let (dir, target_path, _overlay) = create_place_fixtures("draw-text", &target, &overlay);

    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run(
        &[
            "--file".to_owned(),
            target_path.to_string_lossy().into_owned(),
            "--json".to_owned(),
            "draw".to_owned(),
            "text".to_owned(),
            "--x".to_owned(),
            "6".to_owned(),
            "--y".to_owned(),
            "4".to_owned(),
            "--text".to_owned(),
            "I\nWWW".to_owned(),
            "--scale".to_owned(),
            "1".to_owned(),
            "--color".to_owned(),
            "#FF0000".to_owned(),
            "--align".to_owned(),
            "center".to_owned(),
            "--outline-width".to_owned(),
            "2".to_owned(),
            "--outline-color".to_owned(),
            "#000000".to_owned(),
        ],
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let updated = Canvas::load_png(&target_path).unwrap();
    assert_eq!(updated.get_pixel(13, 4), Some(Color::RED));
    assert_eq!(updated.get_pixel(13, 2), Some(Color::BLACK));

    // Invalid --align and --outline-width 9 exit 2
    for bad in [["--align", "justify"], ["--outline-width", "9"]] {
        let mut o = Vec::new();
        let mut e = Vec::new();
        let c = run(
            &[
                "draw".to_owned(),
                "text".to_owned(),
                "--x".to_owned(),
                "0".to_owned(),
                "--y".to_owned(),
                "0".to_owned(),
                "--text".to_owned(),
                "HI".to_owned(),
                bad[0].to_owned(),
                bad[1].to_owned(),
            ],
            &mut o,
            &mut e,
        );
        assert_eq!(c, 2);
    }

    // Plain live draw text omits default align/outline fields for v1 compatibility
    let ok_body = serde_json::to_vec(&serde_json::json!({
        "ok": true,
        "message": "ok",
        "state": {}
    }))
    .unwrap();
    let (url, log, handle) = spawn_mock_api(1, "200 OK", "application/json", ok_body);
    assert_eq!(
        run_live_json(
            &url,
            "tok-191",
            &["draw", "text", "--x", "1", "--y", "2", "--text", "HI"]
        ),
        0
    );
    handle.join().unwrap();
    let calls = log.lock().unwrap();
    let plain_body: Value = serde_json::from_str(&calls[0].body).unwrap();
    drop(calls);
    assert_eq!(
        plain_body,
        serde_json::json!({"x": 1, "y": 2, "text": "HI", "scale": 2})
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn draw_stroke_tip_headless_live_and_validation() {
    use crust_core::{BrushTip, Canvas, Color, Point, StrokeStyle};

    for tip in BrushTip::ALL {
        let target = Canvas::new(16, 16, Color::WHITE).unwrap();
        let overlay = Canvas::new(1, 1, Color::WHITE).unwrap();
        let (dir, target_path, _overlay) =
            create_place_fixtures(&format!("tip-{}", tip.as_str()), &target, &overlay);
        let target_s = target_path.to_string_lossy().into_owned();
        let (code, out, err) = invoke(&[
            "--file",
            &target_s,
            "--json",
            "draw",
            "stroke",
            "--tool",
            "pencil",
            "--color",
            "#000000",
            "--size",
            "5",
            "--tip",
            tip.as_str(),
            "--point",
            "8,8",
        ]);
        assert_eq!(code, 0, "tip={tip:?} stderr={err}");
        let parsed: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(parsed["state"]["brush_tip"], "round");
        let updated = Canvas::load_png(&target_path).unwrap();
        let mut expected = Canvas::new(16, 16, Color::WHITE).unwrap();
        expected.draw_brush_stamp_styled(
            Point::new(8, 8),
            Color::BLACK,
            StrokeStyle::new(5, false).with_tip(tip),
        );
        assert_eq!(updated.as_rgba(), expected.as_rgba(), "tip={tip:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    // Invalid --tip exits 2
    let (code, _out, err) = invoke(&["draw", "stroke", "--tip", "triangle", "--point", "1,1"]);
    assert_eq!(code, 2);
    assert!(err.contains("--tip"));

    // Live mode omits "tip" for default Round and forwards non-Round "tip" in POST /v1/draw/stroke.
    let ok_body = serde_json::to_vec(&json!({"ok": true, "message": "ok", "state": {}})).unwrap();
    let (url, log, handle) = spawn_mock_api(2, "200 OK", "application/json", ok_body);
    assert_eq!(
        run_live_json(
            &url,
            "tok-212",
            &[
                "draw", "stroke", "--tool", "pencil", "--size", "5", "--point", "3,4",
            ],
        ),
        0
    );
    assert_eq!(
        run_live_json(
            &url,
            "tok-212",
            &[
                "draw", "stroke", "--tool", "pencil", "--size", "5", "--tip", "diamond", "--point",
                "3,4",
            ],
        ),
        0
    );
    handle.join().unwrap();
    let calls = log.lock().unwrap();
    let default_body: Value = serde_json::from_str(&calls[0].body).unwrap();
    let diamond_body: Value = serde_json::from_str(&calls[1].body).unwrap();
    drop(calls);
    assert!(
        default_body.get("tip").is_none(),
        "default round live stroke should omit 'tip': {default_body}"
    );
    assert_eq!(default_body["size"], 5);
    assert_eq!(diamond_body["tip"], "diamond");
    assert_eq!(diamond_body["size"], 5);
}

#[cfg(unix)]
mod discovery_trust {
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::Path;

    use crate::live::{DiscoveryError, read_trusted_discovery};

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn automatic_discovery_only_trusts_a_private_directory_and_file() {
        let base = std::env::temp_dir().join(format!("crust-cli-trust-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let dir = base.join("crust");
        fs::create_dir_all(&dir).unwrap();
        set_mode(&dir, 0o700);
        let file = dir.join("session.json");
        fs::write(&file, "{\"url\":\"u\"}").unwrap();
        set_mode(&file, 0o600);
        let me = fs::metadata(&dir).unwrap().uid();
        let other = me.wrapping_add(1);

        assert_eq!(
            read_trusted_discovery(&file, Some(me)).ok().as_deref(),
            Some(b"{\"url\":\"u\"}".as_slice())
        );
        // A missing file is an ordinary read error, not a refusal.
        assert!(matches!(
            read_trusted_discovery(&dir.join("absent.json"), Some(me)),
            Err(DiscoveryError::Unreadable(err)) if err.0.starts_with("Cannot read")
        ));

        let refused = |path: &Path, owner, needle: &str| match read_trusted_discovery(path, owner) {
            Err(DiscoveryError::Refused(err)) => {
                assert!(err.0.starts_with("Refusing session file"), "{}", err.0);
                assert!(err.0.contains(needle), "{}", err.0);
            }
            Err(DiscoveryError::Unreadable(err)) => {
                panic!("expected DiscoveryError::Refused containing {needle:?}, got {err}")
            }
            Ok(_) => panic!("expected DiscoveryError::Refused containing {needle:?}, got Ok"),
        };
        // No established identity means no trust.
        refused(&file, None, "current user cannot be established");
        refused(&file, Some(other), "directory belongs to another user");
        set_mode(&dir, 0o770);
        refused(&file, Some(me), "directory is writable by other users");
        set_mode(&dir, 0o700);
        for mode in [0o640, 0o400, 0o700] {
            set_mode(&file, mode);
            refused(&file, Some(me), "permissions are not 0600");
        }
        set_mode(&file, 0o600);

        // A symlinked directory or file is refused even when its target is private.
        let link = base.join("linked");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        refused(
            &link.join("session.json"),
            Some(me),
            "directory is a symlink",
        );
        let file_link = dir.join("alias.json");
        std::os::unix::fs::symlink(&file, &file_link).unwrap();
        refused(&file_link, Some(me), "not a regular file");
        // An oversized file is refused instead of being parsed from a truncated prefix.
        let big = dir.join("big.json");
        fs::write(&big, vec![b' '; 64 * 1024 + 1]).unwrap();
        set_mode(&big, 0o600);
        refused(&big, Some(me), "larger than a session file");

        // Nothing was modified or removed by the checks.
        assert!(file.exists() && file_link.exists() && link.exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn format_png_output_rejects_oversized_file_without_touching_destination() {
        let base = std::env::temp_dir().join(format!(
            "crust-cli-png-cap-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let existing = base.join("existing.png");
        fs::write(&existing, b"keep-me").unwrap();
        let nested = base.join("never-created").join("out.png");
        let oversized_len = usize::try_from(crust_core::MAX_PNG_FILE_BYTES).unwrap() + 1;
        let oversized = vec![0_u8; oversized_len];

        let err =
            crate::live::format_png_output(oversized.clone(), Some(&existing), false).unwrap_err();
        assert!(err.0.contains("maximum supported size"), "got: {}", err.0);
        assert_eq!(fs::read(&existing).unwrap(), b"keep-me");

        let nested_err =
            crate::live::format_png_output(oversized, Some(&nested), false).unwrap_err();
        assert!(nested_err.0.contains("maximum supported size"));
        assert!(!base.join("never-created").exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn fallback_session_path_and_base_dir_trust_checks() {
        use std::ffi::OsStr;

        use crate::live::resolve_session_path;

        assert_eq!(
            resolve_session_path(Some(OsStr::new("/run/user/42")), Some(42)),
            Some(std::path::PathBuf::from("/run/user/42/crust/session.json"))
        );
        assert_eq!(
            resolve_session_path(None, Some(1000)),
            Some(std::path::PathBuf::from(
                "/tmp/crust-runtime-1000/crust/session.json"
            ))
        );
        assert_eq!(
            resolve_session_path(Some(OsStr::new("")), Some(1000)),
            Some(std::path::PathBuf::from(
                "/tmp/crust-runtime-1000/crust/session.json"
            ))
        );
        assert_eq!(resolve_session_path(None, None), None);

        let base = std::env::temp_dir().join(format!("crust-cli-fallback-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let runtime_base = base.join("crust-runtime-1000");
        let crust_dir = runtime_base.join("crust");
        fs::create_dir_all(&crust_dir).unwrap();
        let file = crust_dir.join("session.json");
        fs::write(&file, b"{}").unwrap();
        set_mode(&file, 0o600);
        set_mode(&crust_dir, 0o700);
        set_mode(&runtime_base, 0o755);

        let me = fs::metadata("/proc/self").unwrap().uid();
        assert!(read_trusted_discovery(&file, Some(me)).is_ok());

        // Group-writable crust-runtime-<uid> base is refused
        set_mode(&runtime_base, 0o770);
        let err = read_trusted_discovery(&file, Some(me)).unwrap_err();
        match err {
            DiscoveryError::Refused(e) => assert!(e.0.contains("writable by other users")),
            DiscoveryError::Unreadable(e) => panic!("expected Refused, got {e}"),
        }

        let _ = fs::remove_dir_all(&base);
    }
}

#[test]
fn encode_live_request_covers_live_local_and_usage_errors() {
    let to_args = |slice: &[&str]| slice.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let req = crate::encode_live_request(&to_args(&[
        "canvas", "new", "--width", "8", "--height", "6",
    ]))
    .unwrap()
    .unwrap();
    assert_eq!(req.method, "POST");
    assert_eq!(req.path, "/v1/canvas/new");
    assert_eq!(req.body, Some(json!({"width": 8, "height": 6})));

    for local in [&["--help"][..], &["version"][..], &["openapi"][..]] {
        assert_eq!(crate::encode_live_request(&to_args(local)).unwrap(), None);
    }

    assert!(crate::encode_live_request(&to_args(&["canvas", "new", "--width", "0"])).is_err());
}
