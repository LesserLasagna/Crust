use std::cell::RefCell;
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use crate::{
    CliConfig, CliResult, CliRunner, SERVER_USAGE, ServerCommand, SubprocessRunner,
    parse_server_args, serve_io,
};

#[derive(Default)]
struct MockRunner {
    calls: RefCell<Vec<Vec<String>>>,
    responses: RefCell<Vec<Result<CliResult, String>>>,
}

impl MockRunner {
    fn with_replies(replies: Vec<Result<CliResult, String>>) -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            responses: RefCell::new(replies.into_iter().rev().collect()),
        }
    }

    fn ok_json(val: &Value) -> CliResult {
        CliResult {
            exit_code: 0,
            stdout: val.to_string(),
            stderr: String::new(),
        }
    }
}

impl CliRunner for MockRunner {
    fn run(&self, argv: &[String]) -> Result<CliResult, String> {
        self.calls.borrow_mut().push(argv.to_vec());
        self.responses
            .borrow_mut()
            .pop()
            .unwrap_or_else(|| Err("No mock CLI reply queued".to_owned()))
    }
}

fn roundtrip_lines(
    lines: &[Value],
    replies: Vec<Result<CliResult, String>>,
) -> (Vec<Value>, Vec<Vec<String>>) {
    let mut input = String::new();
    for line in lines {
        input.push_str(&line.to_string());
        input.push('\n');
    }
    let runner = MockRunner::with_replies(replies);
    let mut out = Vec::new();
    serve_io(Cursor::new(input.as_bytes()), &mut out, &runner).unwrap();
    let stdout = String::from_utf8(out).unwrap();
    let parsed = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect();
    let recorded = runner.calls.borrow().clone();
    (parsed, recorded)
}

fn next_temp_dir(label: &str) -> PathBuf {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("crust-mcp-{label}-{}-{id}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn copy_exec_script(dir: &std::path::Path, name: &str, body: &str) -> PathBuf {
    let src = dir.join(format!("{name}.src"));
    let exe = dir.join(name);
    fs::write(&src, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&src, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let status = Command::new("cp").arg(&src).arg(&exe).status().unwrap();
    assert!(status.success());
    exe
}

#[test]
fn server_args_parse_flags_and_reject_invalid_values() {
    assert!(SERVER_USAGE.contains("crust-mcp"));
    assert_eq!(parse_server_args(&["-h".into()]), Ok(ServerCommand::Help));
    assert_eq!(
        parse_server_args(&["-V".into()]),
        Ok(ServerCommand::Version)
    );
    assert_eq!(
        parse_server_args(&["--version".into()]),
        Ok(ServerCommand::Version)
    );

    let parsed = parse_server_args(&[
        "--cli".into(),
        "/tmp/fake-cli".into(),
        "--file".into(),
        "out.png".into(),
        "--session".into(),
        "sess.json".into(),
        "--url".into(),
        "http://127.0.0.1:4100".into(),
        "--token".into(),
        "tok".into(),
        "--timeout-ms".into(),
        "2500".into(),
    ])
    .unwrap();
    assert_eq!(
        parsed,
        ServerCommand::Serve(CliConfig {
            cli_bin: PathBuf::from("/tmp/fake-cli"),
            default_file: Some("out.png".into()),
            default_session: Some("sess.json".into()),
            default_url: Some("http://127.0.0.1:4100".into()),
            default_token: Some("tok".into()),
            timeout: Duration::from_millis(2500),
        })
    );

    assert!(parse_server_args(&["--unknown".into()]).is_err());
    assert!(parse_server_args(&["--timeout-ms".into(), "0".into()]).is_err());
    assert!(parse_server_args(&["--timeout-ms".into(), "abc".into()]).is_err());
    assert!(parse_server_args(&["--cli".into()]).is_err());
}

#[test]
fn mcp_lifecycle_and_jsonrpc_error_codes_match_spec() {
    let raw_in = concat!(
        "{bad json\n",
        "\n",
        "{\"jsonrpc\":\"1.0\",\"id\":1,\"method\":\"ping\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\"}}\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/unknown\"}\n",
    );
    let runner = MockRunner::default();
    let mut out = Vec::new();
    serve_io(Cursor::new(raw_in.as_bytes()), &mut out, &runner).unwrap();
    let lines: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect();

    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0]["error"]["code"], -32700);
    assert_eq!(lines[1]["error"]["code"], -32600);
    assert_eq!(lines[2]["id"], 2);
    assert_eq!(lines[2]["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(lines[2]["result"]["serverInfo"]["name"], "crust-mcp");
    assert_eq!(
        lines[2]["result"]["serverInfo"]["version"],
        crust_core::version::release_version()
    );
    assert_eq!(lines[3]["id"], 3);
    assert_eq!(lines[3]["result"], json!({}));
    assert_eq!(lines[4]["error"]["code"], -32601);
}

#[test]
fn tools_list_and_primary_cli_argv_mappings_delegate_cleanly() {
    let ok = Ok(MockRunner::ok_json(&json!({"ok": true})));
    let png_reply = Ok(MockRunner::ok_json(
        &json!({"ok": true, "bytes": 4, "png_base64": "AQID"}),
    ));
    let requests = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"crust_get_meta","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"crust_check_updates","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"canvas_new","arguments":{"width":32,"height":16,"fill":"#112233","file":"s.png"}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"draw_shape","arguments":{"kind":"rect","from":{"x":1,"y":2},"to":{"x":8,"y":9},"fill_mode":"both","fill_color":"#FFFFFF","thickness":2}}}),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"canvas_png","arguments":{"file":"s.png"}}}),
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"view_zoom","arguments":{"factor":2.0}}}),
    ];
    let (replies, calls) = roundtrip_lines(
        &requests,
        vec![
            ok.clone(),
            ok.clone(),
            ok.clone(),
            ok,
            png_reply,
            Ok(MockRunner::ok_json(&json!({"ok": true, "zoom": 2.0}))),
        ],
    );
    assert_eq!(replies.len(), 7);
    let listed = replies[0]["result"]["tools"].as_array().unwrap();
    assert_eq!(listed.len(), 30);
    assert_eq!(calls[0], vec!["version", "--json"]);
    assert_eq!(calls[1], vec!["update", "check", "--json"]);
    assert_eq!(
        calls[2],
        vec![
            "canvas", "new", "--width", "32", "--height", "16", "--fill", "#112233", "--file",
            "s.png", "--json"
        ]
    );
    assert_eq!(
        calls[3],
        vec![
            "draw",
            "shape",
            "--kind",
            "rect",
            "--from",
            "1,2",
            "--to",
            "8,9",
            "--fill-mode",
            "both",
            "--fill-color",
            "#FFFFFF",
            "--thickness",
            "2",
            "--json"
        ]
    );
    assert_eq!(replies[5]["result"]["content"][0]["type"], "image");
    assert_eq!(replies[5]["result"]["content"][0]["data"], "AQID");
    assert_eq!(calls[5], vec!["view", "zoom", "--factor", "2", "--json"]);
}

#[test]
fn remaining_tool_variants_and_error_paths_translate_deterministically() {
    let ok = Ok(MockRunner::ok_json(&json!({"ok": true})));
    let fail = Ok(CliResult {
        exit_code: 1,
        stdout: String::new(),
        stderr: "bad file".into(),
    });
    let requests = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"health"}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"canvas_resize","arguments":{"width":64,"height":64,"mode":"stretch"}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"draw_stroke","arguments":{"tool":"pencil","size":3,"points":[{"x":0,"y":0},{"x":4,"y":4}]}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"draw_text","arguments":{"x":2,"y":3,"text":"hi","scale":2}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"selection_set","arguments":{"x":1,"y":1,"width":5,"height":6}}}),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"selection_paste","arguments":{"at":{"x":4,"y":5}}}}),
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"transform_apply","arguments":{"operation":"rotate_90_cw","target":"canvas"}}}),
        json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"history_undo","arguments":{"steps":2}}}),
        json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"state_get"}}),
        json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"no_such_tool"}}),
    ];
    let (replies, calls) = roundtrip_lines(
        &requests,
        vec![
            ok.clone(),
            ok.clone(),
            ok.clone(),
            ok.clone(),
            ok.clone(),
            ok.clone(),
            ok.clone(),
            ok,
            fail,
        ],
    );
    assert_eq!(calls[0], vec!["health", "--json"]);
    assert_eq!(
        calls[1],
        vec![
            "canvas", "resize", "--width", "64", "--height", "64", "--mode", "stretch", "--json"
        ]
    );
    assert_eq!(
        calls[4],
        vec![
            "select", "set", "--x", "1", "--y", "1", "--width", "5", "--height", "6", "--json"
        ]
    );
    assert_eq!(calls[5], vec!["select", "paste", "--at", "4,5", "--json"]);
    assert_eq!(
        calls[6],
        vec![
            "transform",
            "--op",
            "rotate_90_cw",
            "--target",
            "canvas",
            "--json"
        ]
    );
    assert_eq!(calls[7], vec!["history", "undo", "--steps", "2", "--json"]);
    assert_eq!(replies[8]["result"]["isError"], true);
    assert_eq!(replies[9]["error"]["code"], -32602);
}

#[test]
fn resources_and_prompts_serve_expected_payloads() {
    let replies_in = vec![
        Ok(MockRunner::ok_json(&json!({"width": 32, "height": 32}))),
        Ok(MockRunner::ok_json(&json!({"png_base64": "AAAA"}))),
        Ok(MockRunner::ok_json(
            &json!({"openapi": "3.1.0", "yaml": "openapi: 3.1.0\n"}),
        )),
    ];
    let requests = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"resources/list"}),
        json!({"jsonrpc":"2.0","id":2,"method":"resources/read","params":{"uri":"crust://state"}}),
        json!({"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":"crust://canvas.png"}}),
        json!({"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":"crust://openapi.yaml"}}),
        json!({"jsonrpc":"2.0","id":5,"method":"resources/read","params":{"uri":"crust://missing"}}),
        json!({"jsonrpc":"2.0","id":6,"method":"prompts/list"}),
        json!({"jsonrpc":"2.0","id":7,"method":"prompts/get","params":{"name":"pixel_art_sprite","arguments":{"subject":"sword","size":"16"}}}),
        json!({"jsonrpc":"2.0","id":8,"method":"prompts/get","params":{"name":"unknown_prompt"}}),
    ];
    let (out, calls) = roundtrip_lines(&requests, replies_in);
    assert_eq!(out[0]["result"]["resources"].as_array().unwrap().len(), 3);
    assert_eq!(
        out[1]["result"]["contents"][0]["mimeType"],
        "application/json"
    );
    assert_eq!(out[2]["result"]["contents"][0]["blob"], "AAAA");
    assert_eq!(out[3]["result"]["contents"][0]["text"], "openapi: 3.1.0\n");
    assert_eq!(out[4]["error"]["code"], -32602);
    assert_eq!(out[5]["result"]["prompts"].as_array().unwrap().len(), 3);
    assert!(
        out[6]["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("sword")
    );
    assert_eq!(out[7]["error"]["code"], -32602);
    assert_eq!(calls.len(), 3);
}

#[test]
fn subprocess_runner_executes_argv_captures_failures_and_enforces_timeout() {
    let dir = next_temp_dir("runner");
    let ok_bin = copy_exec_script(
        &dir,
        "cli-ok",
        "#!/bin/sh\nprintf '{\"args\":\"%s\"}\\n' \"$*\"\n",
    );
    let runner_ok = SubprocessRunner::new(CliConfig {
        cli_bin: ok_bin,
        default_file: Some("canvas.png".into()),
        timeout: Duration::from_secs(2),
        ..CliConfig::default()
    });
    let res = runner_ok.run(&["state".into(), "--json".into()]).unwrap();
    assert_eq!(res.exit_code, 0);
    assert!(res.stdout.contains("--file canvas.png state --json"));

    let fail_bin = copy_exec_script(&dir, "cli-fail", "#!/bin/sh\necho 'boom' >&2\nexit 2\n");
    let runner_fail = SubprocessRunner::new(CliConfig {
        cli_bin: fail_bin,
        ..CliConfig::default()
    });
    let fail_res = runner_fail.run(&["bad".into()]).unwrap();
    assert_eq!(fail_res.exit_code, 2);
    assert_eq!(fail_res.stderr.trim(), "boom");

    let slow_bin = copy_exec_script(&dir, "cli-slow", "#!/bin/sh\nexec sleep 5\n");
    let runner_slow = SubprocessRunner::new(CliConfig {
        cli_bin: slow_bin,
        timeout: Duration::from_millis(60),
        ..CliConfig::default()
    });
    let timeout_err = runner_slow.run(&["health".into()]).unwrap_err();
    assert!(timeout_err.contains("timed out"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn protocol_error_and_prompt_edge_cases_return_expected_responses() {
    let fail_empty_err = Ok(CliResult {
        exit_code: 1,
        stdout: "cli failure detail".into(),
        stderr: String::new(),
    });
    let fail_with_err = Ok(CliResult {
        exit_code: 1,
        stdout: String::new(),
        stderr: "disk error".into(),
    });
    let requests = vec![
        json!(42),
        json!({"jsonrpc":"2.0","id":1}),
        json!({"jsonrpc":"2.0","id":2,"method":"initialize"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":[]}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"state_get"}}),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"state_get"}}),
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"canvas_png","arguments":{"out":"p.png"}}}),
        json!({"jsonrpc":"2.0","id":8,"method":"resources/read","params":[]}),
        json!({"jsonrpc":"2.0","id":9,"method":"resources/read","params":{}}),
        json!({"jsonrpc":"2.0","id":10,"method":"resources/read","params":{"uri":"crust://state"}}),
        json!({"jsonrpc":"2.0","id":11,"method":"resources/read","params":{"uri":"crust://state"}}),
        json!({"jsonrpc":"2.0","id":12,"method":"resources/read","params":{"uri":"crust://state"}}),
        json!({"jsonrpc":"2.0","id":13,"method":"resources/read","params":{"uri":"crust://canvas.png"}}),
        json!({"jsonrpc":"2.0","id":14,"method":"resources/read","params":{"uri":"crust://openapi.yaml"}}),
        json!({"jsonrpc":"2.0","id":15,"method":"prompts/get","params":[]}),
        json!({"jsonrpc":"2.0","id":16,"method":"prompts/get","params":{}}),
        json!({"jsonrpc":"2.0","id":17,"method":"prompts/get","params":{"name":"annotate_screenshot","arguments":{"path":"a.png","note":"bug"}}}),
        json!({"jsonrpc":"2.0","id":18,"method":"prompts/get","params":{"name":"inspect_and_transform","arguments":{"operation":"rotate_180"}}}),
    ];
    let replies = vec![
        fail_empty_err.clone(),
        Err("spawn failed".into()),
        Ok(MockRunner::ok_json(
            &json!({"ok":true,"path":"p.png","bytes":10}),
        )),
        fail_empty_err,
        fail_with_err,
        Ok(CliResult {
            exit_code: 0,
            stdout: "{bad".into(),
            stderr: String::new(),
        }),
        Ok(MockRunner::ok_json(&json!({"ok":true}))),
        Ok(MockRunner::ok_json(&json!({"ok":true}))),
    ];
    let (out, _) = roundtrip_lines(&requests, replies);
    assert_eq!(out[0]["error"]["code"], -32600);
    assert_eq!(out[1]["error"]["code"], -32600);
    assert_eq!(out[2]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(out[3]["error"]["code"], -32602);
    assert_eq!(out[4]["error"]["code"], -32602);
    assert!(
        out[5]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("exited with code 1")
    );
    assert_eq!(out[6]["result"]["isError"], true);
    assert_eq!(out[7]["result"]["content"][0]["type"], "text");
    assert_eq!(out[8]["error"]["code"], -32602);
    assert_eq!(out[9]["error"]["code"], -32602);
    assert_eq!(out[10]["error"]["code"], -32603);
    assert_eq!(out[11]["error"]["code"], -32603);
    assert_eq!(out[12]["error"]["code"], -32603);
    assert_eq!(out[13]["error"]["code"], -32603);
    assert_eq!(out[14]["error"]["code"], -32603);
    assert_eq!(out[15]["error"]["code"], -32602);
    assert_eq!(out[16]["error"]["code"], -32602);
    assert!(
        out[17]["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("a.png")
    );
    assert!(
        out[18]["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("rotate_180")
    );
}

#[test]
fn all_remaining_tools_and_argument_validation_errors() {
    let ok = Ok(MockRunner::ok_json(&json!({"ok": true})));
    let valid_names_args: Vec<(&str, Value)> = vec![
        ("canvas_open", json!({"path":"in.png"})),
        ("canvas_save", json!({"path":"out.png"})),
        ("canvas_clear", json!({"fill":"#000000"})),
        ("draw_fill", json!({"x":3,"y":4,"color":"#FF0000"})),
        ("draw_eyedropper", json!({"x":1,"y":2,"slot":"secondary"})),
        ("selection_move", json!({"dx":2,"dy":-3})),
        ("selection_commit", json!({})),
        ("selection_cancel", json!({})),
        ("selection_cut", json!({})),
        ("selection_copy", json!({})),
        ("selection_delete", json!({})),
        ("selection_crop", json!({})),
        ("history_redo", json!({"steps":1})),
        ("view_zoom", json!({"step":"in"})),
    ];
    let mut requests: Vec<Value> = valid_names_args
        .iter()
        .enumerate()
        .map(|(i, (n, a))| json!({"jsonrpc":"2.0","id":i+1,"method":"tools/call","params":{"name":n,"arguments":a}}))
        .collect();
    let invalid_reqs = [
        json!({"jsonrpc":"2.0","id":101,"method":"tools/call","params":{"name":"state_get","arguments":[]}}),
        json!({"jsonrpc":"2.0","id":102,"method":"tools/call","params":{"name":"canvas_open","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":103,"method":"tools/call","params":{"name":"canvas_new","arguments":{"width":"x","height":4}}}),
        json!({"jsonrpc":"2.0","id":104,"method":"tools/call","params":{"name":"draw_stroke","arguments":{"size":"big","points":[]}}}),
        json!({"jsonrpc":"2.0","id":105,"method":"tools/call","params":{"name":"draw_stroke","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":106,"method":"tools/call","params":{"name":"draw_shape","arguments":{"kind":"line","from":123,"to":{"x":1,"y":1}}}}),
        json!({"jsonrpc":"2.0","id":107,"method":"tools/call","params":{"name":"draw_shape","arguments":{"kind":"line","from":{"x":"bad","y":0},"to":{"x":1,"y":1}}}}),
        json!({"jsonrpc":"2.0","id":108,"method":"tools/call","params":{"name":"view_zoom","arguments":{"factor":1.5,"step":"in"}}}),
        json!({"jsonrpc":"2.0","id":109,"method":"tools/call","params":{"name":"canvas_clear","arguments":{"fill":99}}}),
    ];
    requests.extend(invalid_reqs);
    let replies = vec![ok; valid_names_args.len()];
    let (out, calls) = roundtrip_lines(&requests, replies);
    assert_eq!(calls.len(), valid_names_args.len());
    assert_eq!(
        calls[0],
        vec!["canvas", "open", "--path", "in.png", "--json"]
    );
    assert_eq!(
        calls[5],
        vec!["select", "move", "--dx", "2", "--dy", "-3", "--json"]
    );
    assert_eq!(calls[12], vec!["history", "redo", "--steps", "1", "--json"]);
    assert_eq!(calls[13], vec!["view", "zoom", "--step", "in", "--json"]);
    for item in &out[valid_names_args.len()..] {
        assert_eq!(item["error"]["code"], -32602);
    }
}

#[test]
fn subprocess_runner_forwards_config_flags_and_handles_missing_binary() {
    let dir = next_temp_dir("cfg");
    let ok_bin = copy_exec_script(&dir, "cli-echo", "#!/bin/sh\nprintf '%s\\n' \"$*\"\n");
    let runner = SubprocessRunner::new(CliConfig {
        cli_bin: ok_bin,
        default_file: Some("def.png".into()),
        default_session: Some("sess.json".into()),
        default_url: Some("http://127.0.0.1:9000".into()),
        default_token: Some("tok123".into()),
        timeout: Duration::from_secs(2),
    });
    assert_eq!(
        runner.config().default_session.as_deref(),
        Some("sess.json")
    );
    let live_res = runner.run(&["health".into(), "--json".into()]).unwrap();
    assert!(!live_res.stdout.contains("def.png"));
    assert!(
        live_res.stdout.contains(
            "--session sess.json --url http://127.0.0.1:9000 --token tok123 health --json"
        )
    );

    let file_res = runner
        .run(&[
            "state".into(),
            "--file".into(),
            "override.png".into(),
            "--json".into(),
        ])
        .unwrap();
    assert_eq!(file_res.stdout.trim(), "state --file override.png --json");

    let missing = SubprocessRunner::new(CliConfig {
        cli_bin: dir.join("definitely-missing-crust-cli-bin"),
        ..CliConfig::default()
    });
    assert!(
        missing
            .run(&["health".into()])
            .unwrap_err()
            .contains("Failed spawning")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn canvas_place_tool_delegates_to_crust_cli() {
    let ok = Ok(MockRunner::ok_json(&json!({"ok": true})));
    let requests = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"canvas_place","arguments":{"path":"sticker.png","at":{"x":4,"y":5},"commit":true,"file":"target.png"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"canvas_place","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"canvas_place","arguments":{"path":"sticker.png","commit":false,"file":"target.png"}}}),
    ];
    let (out, calls) = roundtrip_lines(&requests, vec![ok]);
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0],
        vec![
            "canvas",
            "place",
            "--path",
            "sticker.png",
            "--at",
            "4,5",
            "--commit",
            "--file",
            "target.png",
            "--json"
        ]
    );
    assert_eq!(out[0]["result"]["isError"], false);
    assert_eq!(out[1]["error"]["code"], -32602);
    assert_eq!(out[2]["error"]["code"], -32602);
}

#[test]
fn canvas_place_rejects_commit_false_with_default_file_without_modifying_target() {
    let dir = next_temp_dir("place-default-file");
    let target = dir.join("default.png");
    fs::write(&target, b"untouched-png-bytes").unwrap();

    let ok_bin = copy_exec_script(&dir, "cli-touch", "#!/bin/sh\necho OVERWRITTEN\n");
    let runner = SubprocessRunner::new(CliConfig {
        cli_bin: ok_bin,
        default_file: Some(target.to_string_lossy().into_owned()),
        ..CliConfig::default()
    });
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "canvas_place",
            "arguments": {
                "path": "sticker.png",
                "commit": false
            }
        }
    });
    let input = format!("{req}\n");
    let mut output = Vec::new();
    serve_io(Cursor::new(input.as_bytes()), &mut output, &runner).unwrap();
    let resp: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(resp["error"]["code"], -32602);
    assert_eq!(fs::read(&target).unwrap(), b"untouched-png-bytes");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn selection_resize_and_paste_options_delegate_to_crust_cli() {
    let ok = Ok(MockRunner::ok_json(&json!({"ok": true})));
    let requests = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"selection_resize","arguments":{"width":40,"height":30}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"selection_paste","arguments":{"at":{"x":5,"y":6},"width":20,"height":15,"alpha":true}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"selection_resize","arguments":{"width":0,"height":10}}}),
    ];
    let (out, calls) = roundtrip_lines(&requests, vec![ok.clone(), ok]);
    assert_eq!(calls.len(), 2);
    assert_eq!(
        calls[0],
        vec![
            "select", "resize", "--width", "40", "--height", "30", "--json"
        ]
    );
    assert_eq!(
        calls[1],
        vec![
            "select", "paste", "--at", "5,6", "--width", "20", "--height", "15", "--alpha",
            "--json"
        ]
    );
    assert_eq!(out[0]["result"]["isError"], false);
    assert_eq!(out[1]["result"]["isError"], false);
    assert_eq!(out[2]["error"]["code"], -32602);
}

#[test]
fn draw_text_align_and_outline_delegate_to_crust_cli() {
    let ok = Ok(MockRunner::ok_json(&json!({"ok": true})));
    let bad_cli = Ok(CliResult {
        exit_code: 2,
        stdout: String::new(),
        stderr: "crust-cli: --outline-width must be in 0..=8".into(),
    });
    let requests = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"draw_text","arguments":{"x":6,"y":4,"text":"HI","align":"center","outline_width":2,"outline_color":"#000000"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"draw_text","arguments":{"x":6,"y":4,"text":"HI","outline_width":9}}}),
    ];
    let (out, calls) = roundtrip_lines(&requests, vec![ok, bad_cli]);
    assert_eq!(calls.len(), 2);
    assert_eq!(
        calls[0],
        vec![
            "draw",
            "text",
            "--x",
            "6",
            "--y",
            "4",
            "--text",
            "HI",
            "--align",
            "center",
            "--outline-width",
            "2",
            "--outline-color",
            "#000000",
            "--json"
        ]
    );
    assert_eq!(calls[1][..8], calls[0][..8]);
    assert_eq!(&calls[1][8..], ["--outline-width", "9", "--json"]);
    assert_eq!(out[0]["result"]["isError"], false);
    assert_eq!(out[1]["result"]["isError"], true);
}

#[test]
fn draw_stroke_tip_schema_and_argv_forwarding() {
    let tools = crate::tools::list_tools_json();
    let draw_stroke = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "draw_stroke")
        .unwrap();
    assert_eq!(
        draw_stroke["inputSchema"]["properties"]["tip"]["enum"],
        json!(["round", "square", "pixel_1px", "diamond", "dither"])
    );

    let ok = Ok(MockRunner::ok_json(&json!({"ok": true})));
    let requests = vec![json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "draw_stroke",
            "arguments": {
                "tool": "pencil",
                "size": 5,
                "tip": "dither",
                "points": [{"x": 2, "y": 3}, {"x": 8, "y": 3}]
            }
        }
    })];
    let (out, calls) = roundtrip_lines(&requests, vec![ok]);
    assert_eq!(out[0]["result"]["isError"], false);
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0],
        vec![
            "draw",
            "stroke",
            "--tool",
            "pencil",
            "--size",
            "5",
            "--tip",
            "dither",
            "--points",
            "[{\"x\":2,\"y\":3},{\"x\":8,\"y\":3}]",
            "--json"
        ]
    );
}

#[test]
fn mcp_tool_catalog_matches_core_operation_catalogue() {
    use crust_core::catalog::{FieldType, OPERATIONS};

    let listed = crate::tools::list_tools_json();
    let tools = listed.as_array().unwrap();
    let expected: Vec<_> = OPERATIONS
        .iter()
        .filter(|spec| spec.mcp_name.is_some())
        .collect();
    assert_eq!(tools.len(), expected.len());

    for (tool, spec) in tools.iter().zip(expected.iter()) {
        assert_eq!(tool["name"], json!(spec.mcp_name.unwrap()));
        let schema = &tool["inputSchema"];
        let props = schema["properties"].as_object().unwrap();
        assert_eq!(props.contains_key("file"), spec.supports_file);
        for field in spec.fields {
            let prop = &props[field.name];
            match field.kind {
                FieldType::Enum(e) => assert_eq!(prop["enum"], json!(e.wire_values())),
                FieldType::Integer { min, max } => {
                    assert_eq!(prop.get("minimum").and_then(Value::as_i64), min);
                    assert_eq!(prop.get("maximum").and_then(Value::as_i64), max);
                }
                FieldType::Number { min, max } => {
                    assert_eq!(prop.get("minimum").and_then(Value::as_f64), min);
                    assert_eq!(prop.get("maximum").and_then(Value::as_f64), max);
                }
                FieldType::StrokePoints => {
                    assert_eq!(prop["minItems"], json!(1));
                    assert_eq!(prop["maxItems"], json!(crust_core::MAX_STROKE_POINTS));
                }
                _ => {}
            }
        }
        let req: Vec<&str> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let expected_req: Vec<&str> = spec
            .fields
            .iter()
            .filter(|f| f.mcp_required)
            .map(|f| f.name)
            .collect();
        assert_eq!(req, expected_req);
    }
}

#[test]
fn live_only_tools_reject_explicit_file_before_spawning_even_with_live_session() {
    let requests = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"selection_delete","arguments":{"file":"/tmp/other.png"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"history_undo","arguments":{"steps":1,"file":"/tmp/other.png"}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"crust_get_meta","arguments":{"file":"/tmp/other.png"}}}),
    ];
    let (replies, calls) = roundtrip_lines(&requests, Vec::new());
    assert!(
        calls.is_empty(),
        "expected zero spawned CLI calls, got {calls:?}"
    );
    for reply in &replies {
        assert_eq!(reply["error"]["code"], -32602);
        let msg = reply["error"]["message"].as_str().unwrap_or("");
        assert!(
            msg.contains("file") && !msg.contains("live crust GUI session"),
            "unexpected error message: {msg}"
        );
    }
}

#[test]
fn all_catalogued_mcp_tools_translate_minimal_valid_arguments_to_cli_argv() {
    use crust_core::catalog::{FieldType, OPERATIONS};

    fn sample_value(kind: FieldType) -> Value {
        match kind {
            FieldType::Int32 => json!(1),
            FieldType::Integer { min, .. } => json!(min.unwrap_or(1)),
            FieldType::Number { min, .. } => json!(min.unwrap_or(1.0)),
            FieldType::String { .. } | FieldType::NullableString { .. } => json!("sample"),
            FieldType::RgbaHex => json!("#ff0000"),
            FieldType::Boolean => json!(true),
            FieldType::Point => json!({"x": 1, "y": 2}),
            FieldType::StrokePoints => json!([{"x": 1, "y": 2}]),
            FieldType::Enum(e) => json!(e.wire_values()[0]),
        }
    }

    let mut checked = 0usize;
    for spec in OPERATIONS {
        let Some(name) = spec.mcp_name else {
            continue;
        };
        let mut params = serde_json::Map::new();
        for field in spec.fields {
            let pick =
                field.mcp_required || spec.one_of_required.first().copied() == Some(field.name);
            if pick {
                params.insert(field.name.to_owned(), sample_value(field.kind));
            }
        }
        let argv = crate::tools::tool_call_to_argv_with_target(name, &Value::Object(params), false)
            .unwrap_or_else(|err| panic!("tool '{name}' failed minimal argv translation: {err}"));
        let prefix: Vec<String> = spec.cli_command.iter().map(|s| (*s).to_owned()).collect();
        assert!(
            argv.starts_with(&prefix),
            "tool '{name}' argv {argv:?} did not start with {prefix:?}"
        );
        assert_eq!(
            argv.last().map(String::as_str),
            Some("--json"),
            "tool '{name}' argv {argv:?} did not end with --json"
        );
        checked += 1;
    }
    assert_eq!(checked, 30);
    assert_eq!(
        crate::tools::tool_call_to_argv_with_target("view_zoom", &json!({"step": "in"}), false)
            .unwrap(),
        vec!["view", "zoom", "--step", "in", "--json"]
    );
}
