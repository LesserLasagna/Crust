//! `scripts/sentry-alerts` against a fake Sentry: fake `cargo` and `curl`
//! executables installed beside each test's files, steered by files there,
//! and recording their arguments.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use xtask::alerts::{MONITORS, Target, render_alert, render_monitor};

const TOKEN: &str = "s3cret-token-value";

const FAKE_CARGO: &str = r#"#!/usr/bin/env bash
here=$(dirname "$0")
printf '%s\n' "$*" >"$here/cargo.args"
cat "$here/bodies.jsonl"
"#;

// GET answers from <kind>.json (and <kind>.headers) where kind is detectors
// or workflows; a POST answers id 99 + the number of writes so far; `reject` makes
// every write fail.
const FAKE_CURL: &str = r#"#!/usr/bin/env bash
here=$(dirname "$0")
printf '%s\n' "$*" >>"$here/curl.log"
method=GET headers= data= url=
while [ "$#" -gt 0 ]; do
  case "$1" in
    --header)
      case "$2" in
        @*)
          printf '%s\n' "${2#@}" >"$here/auth.path"
          cat "${2#@}" >>"$here/auth.seen"
          ;;
      esac
      shift 2
      ;;
    --dump-header) headers=$2; shift 2 ;;
    --request) method=$2; shift 2 ;;
    --data-binary) data=$2; shift 2 ;;
    --max-time) shift 2 ;;
    --*) shift ;;
    *) url=$1; shift ;;
  esac
done
case "$url" in
  */workflows/*) kind=workflows ;;
  *) kind=detectors ;;
esac
if [ "$method" = GET ]; then
  if [ -f "$here/$kind.headers" ]; then cp "$here/$kind.headers" "$headers"; else printf 'HTTP/2 200\r\n' >"$headers"; fi
  cat "$here/$kind.json"
  exit 0
fi
printf '%s %s %s\n' "$method" "$url" "$data" >>"$here/writes.log"
if [ -f "$here/reject" ]; then
  printf '{"detail":"rejected by fake"}'
  exit 22
fi
printf '{"id":"%s"}' "$((99 + $(wc -l <"$here/writes.log")))"
"#;

const CRASH: &str = "Crust crash-free sessions drop";
const SPIKE: &str = "Crust error spike";
const ALERT: &str = "Crust alert notifications";
const API: &str = "https://sentry.example/api/0/organizations/acme";

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A scratch directory holding the fakes and their steering files.
struct Fake {
    dir: PathBuf,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Waits for `command` with a deadline, killing it when the deadline passes.
#[expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test helper fails the test on a spawn error or a hang"
)]
fn run_bounded(command: &mut Command) -> (Option<i32>, String, String) {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().expect("try_wait") {
            break status;
        }
        if Instant::now() > deadline {
            child.kill().expect("kill");
            child.wait().expect("reap");
            panic!("command did not finish within 60s");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut stdout = String::new();
    let mut stderr = String::new();
    child
        .stdout
        .take()
        .expect("stdout")
        .read_to_string(&mut stdout)
        .expect("read stdout");
    child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut stderr)
        .expect("read stderr");
    (status.code(), stdout, stderr)
}

/// A JSON list of `(id, name, type)` entries, as Sentry lists them.
fn listing(entries: &[(&str, &str, &str)]) -> String {
    let items: Vec<String> = entries
        .iter()
        .map(|(id, name, kind)| format!(r#"{{"id":"{id}","name":"{name}","type":"{kind}"}}"#))
        .collect();
    format!("[{}]", items.join(","))
}

impl Fake {
    /// Installs fake `cargo` and `curl` serving `detectors` and `workflows`.
    #[expect(
        clippy::expect_used,
        reason = "a test helper fails the test on setup errors"
    )]
    fn new(detectors: &str, workflows: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("crust-sentry-alerts-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).expect("mkdir");
        let fake = Self { dir };
        for (name, text) in [("cargo", FAKE_CARGO), ("curl", FAKE_CURL)] {
            let source = fake.dir.join("src").join(name);
            fs::write(&source, text).expect("write fake source");
            // Installed by a child process, never written here: a write
            // descriptor inherited by another test's fork would make the
            // executable busy (ETXTBSY).
            let (code, _, err) = run_bounded(
                Command::new("install")
                    .arg("-m")
                    .arg("0755")
                    .arg(&source)
                    .arg(fake.dir.join(name)),
            );
            assert_eq!(code, Some(0), "{err}");
        }
        let target =
            Target::from_args(&["--integration-id".to_owned(), "42".to_owned()]).expect("target");
        let mut bodies: Vec<String> = MONITORS
            .iter()
            .map(|monitor| render_monitor(monitor, &target))
            .collect();
        bodies.push(render_alert(&target));
        fake.write("bodies.jsonl", &(bodies.join("\n") + "\n"));
        fake.write("detectors.json", detectors);
        fake.write("workflows.json", workflows);
        fake
    }

    #[expect(
        clippy::expect_used,
        reason = "a test helper fails the test on setup errors"
    )]
    fn write(&self, name: &str, text: &str) {
        fs::write(self.dir.join(name), text).expect("write steering file");
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.dir.join(name)).unwrap_or_default()
    }

    fn writes(&self) -> Vec<String> {
        self.read("writes.log").lines().map(String::from).collect()
    }

    /// Runs `scripts/sentry-alerts MODE` with only `env` set besides `PATH`.
    fn run(&self, mode: &str, env: &[(&str, &str)]) -> (Option<i32>, String, String) {
        let mut command = Command::new("bash");
        command
            .arg(repo_root().join("scripts/sentry-alerts"))
            .arg(mode)
            .env_clear()
            .env(
                "PATH",
                format!("{}:/usr/local/bin:/usr/bin:/bin", self.dir.display()),
            )
            .env("TMPDIR", &self.dir);
        for (key, value) in env {
            command.env(key, value);
        }
        run_bounded(&mut command)
    }

    fn apply(&self) -> (Option<i32>, String, String) {
        self.run(
            "apply",
            &[
                ("SENTRY_ORG", "acme"),
                ("SENTRY_AUTH_TOKEN", TOKEN),
                ("SENTRY_SLACK_INTEGRATION_ID", "42"),
                ("SENTRY_URL", "https://sentry.example/"),
            ],
        )
    }
}

#[test]
fn apply_updates_existing_monitors_creates_missing_ones_and_connects_the_alert() {
    let fake = Fake::new(
        &listing(&[
            ("7", CRASH, "metric_issue"),
            ("8", SPIKE, "error"),
            ("9", "Other", "metric_issue"),
        ]),
        &listing(&[("5", ALERT, "alert")]),
    );
    let (code, out, err) = fake.apply();
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(
        out,
        format!(
            "updated monitor '{CRASH}' (id 7)\ncreated monitor '{SPIKE}' (id 101)\nupdated alert '{ALERT}' (id 5)\n"
        )
    );
    let writes = fake.writes();
    assert_eq!(writes.len(), 3, "{writes:?}");
    assert!(writes[0].starts_with(&format!("PUT {API}/detectors/7/ {{\"name\":\"{CRASH}\"")));
    assert!(writes[1].starts_with(&format!(
        "POST {API}/projects/crust-desktop/detectors/ {{\"name\":\"{SPIKE}\""
    )));
    assert!(writes[2].starts_with(&format!("PUT {API}/workflows/5/ {{\"name\":\"{ALERT}\"")));
    assert!(
        writes[2].contains(r#""detectorIds":[7,101]"#),
        "{}",
        writes[2]
    );
    assert!(writes[2].contains(r#""targetDisplay":"crust-alerts""#));
    assert_eq!(
        fake.read("cargo.args"),
        "xtask sentry-alerts --integration-id 42 --project crust-desktop --environment desktop --channel #crust-alerts\n"
    );
    let log = fake.read("curl.log");
    assert!(log.contains(&format!(
        "{API}/detectors/?project=crust-desktop&per_page=100"
    )));
    assert!(log.contains(&format!("{API}/workflows/?per_page=100")));
}

#[test]
fn apply_creates_everything_in_an_empty_organization() {
    let fake = Fake::new("[]", "[]");
    let (code, out, err) = fake.apply();
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        out.ends_with(&format!("created alert '{ALERT}' (id 102)\n")),
        "{out}"
    );
    let writes = fake.writes();
    assert!(writes[2].starts_with(&format!("POST {API}/workflows/ ")));
    assert!(writes[2].contains(r#""detectorIds":[100,101]"#));
}

#[test]
fn apply_keeps_the_token_out_of_argv_and_output_and_removes_its_header_file() {
    let fake = Fake::new("[]", "[]");
    let (code, out, err) = fake.apply();
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(!fake.read("curl.log").contains(TOKEN));
    assert!(!out.contains(TOKEN) && !err.contains(TOKEN));
    let seen = fake.read("auth.seen");
    assert_eq!(
        seen.matches(&format!("Authorization: Bearer {TOKEN}"))
            .count(),
        5
    );
    let header_file = fake.read("auth.path");
    assert_ne!(header_file.trim(), "");
    assert!(!Path::new(header_file.trim()).exists());
}

#[test]
fn apply_without_credentials_stops_before_contacting_sentry() {
    let fake = Fake::new("[]", "[]");
    let cases: [(&[(&str, &str)], &str); 3] = [
        (
            &[
                ("SENTRY_ORG", "acme"),
                ("SENTRY_SLACK_INTEGRATION_ID", "42"),
            ],
            "SENTRY_AUTH_TOKEN is required",
        ),
        (
            &[
                ("SENTRY_AUTH_TOKEN", TOKEN),
                ("SENTRY_SLACK_INTEGRATION_ID", "42"),
            ],
            "SENTRY_ORG is required",
        ),
        (
            &[("SENTRY_ORG", "acme"), ("SENTRY_AUTH_TOKEN", TOKEN)],
            "SENTRY_SLACK_INTEGRATION_ID is required",
        ),
    ];
    for (env, message) in cases {
        let (code, _, err) = fake.run("apply", env);
        assert_eq!(code, Some(2), "{err}");
        assert!(err.contains(message), "{err}");
    }
    assert_eq!(fake.read("curl.log"), "");
    assert_eq!(fake.read("cargo.args"), "");
}

#[test]
fn apply_refuses_a_paginated_list() {
    for kind in ["detectors", "workflows"] {
        let fake = Fake::new("[]", "[]");
        fake.write(
            &format!("{kind}.headers"),
            "HTTP/2 200\r\nLink: <x>; rel=\"previous\"; results=\"false\", <y>; rel=\"next\"; results=\"true\"; cursor=\"0:100:0\"\r\n",
        );
        let (code, _, err) = fake.apply();
        assert_eq!(code, Some(1), "{kind}: {err}");
        assert!(err.contains("more than one page"), "{err}");
        assert_eq!(fake.writes(), [] as [std::string::String; 0]);
    }
}

#[test]
fn apply_refuses_duplicate_names_before_any_write() {
    let monitors = Fake::new(
        &listing(&[("3", SPIKE, "metric_issue"), ("4", SPIKE, "metric_issue")]),
        "[]",
    );
    let (code, _, err) = monitors.apply();
    assert_eq!(code, Some(1));
    assert!(
        err.contains(&format!("more than one monitor named '{SPIKE}'")),
        "{err}"
    );
    assert_eq!(monitors.writes(), [] as [std::string::String; 0]);
    let alerts = Fake::new(
        "[]",
        &listing(&[("5", ALERT, "alert"), ("6", ALERT, "alert")]),
    );
    let (code, _, err) = alerts.apply();
    assert_eq!(code, Some(1));
    assert!(
        err.contains(&format!("more than one alert named '{ALERT}'")),
        "{err}"
    );
    assert_eq!(alerts.writes(), [] as [std::string::String; 0]);
}

#[test]
fn apply_stops_at_the_first_rejected_write() {
    let fake = Fake::new("[]", "[]");
    fake.write("reject", "");
    let (code, out, err) = fake.apply();
    assert_eq!(code, Some(1));
    assert!(out.is_empty(), "{out}");
    assert!(err.contains("rejected by fake"), "{err}");
    assert!(err.contains(&format!(
        "Sentry rejected the creation of monitor '{CRASH}'"
    )));
    assert_eq!(fake.writes().len(), 1);
}

#[test]
fn apply_rejects_a_list_that_is_not_an_array() {
    let fake = Fake::new(r#"{"detail":"nope"}"#, "[]");
    let (code, _, err) = fake.apply();
    assert_eq!(code, Some(1));
    assert!(err.contains("unexpected list of monitors"), "{err}");
    assert_eq!(fake.writes(), [] as [std::string::String; 0]);
}

#[test]
fn plan_prints_the_bodies_without_contacting_sentry() {
    let fake = Fake::new("[]", "[]");
    let (code, out, err) = fake.run(
        "plan",
        &[
            ("SENTRY_SLACK_INTEGRATION_ID", "42"),
            ("SENTRY_ALERT_CHANNEL", "#ops"),
        ],
    );
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(out, fake.read("bodies.jsonl"));
    assert!(fake.read("cargo.args").ends_with("--channel #ops\n"));
    assert_eq!(fake.read("curl.log"), "");
}

#[test]
fn unknown_or_missing_command_prints_usage() {
    let fake = Fake::new("[]", "[]");
    for mode in ["delete", ""] {
        let (code, _, err) = fake.run(mode, &[("SENTRY_SLACK_INTEGRATION_ID", "42")]);
        assert_eq!(code, Some(2));
        assert!(
            err.starts_with("usage: scripts/sentry-alerts plan|apply"),
            "{err}"
        );
    }
}
