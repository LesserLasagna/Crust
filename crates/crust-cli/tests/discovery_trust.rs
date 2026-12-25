//! End-to-end subprocess tests for `crust-cli` automatic session discovery trust checks.

#![cfg(unix)]

use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

struct StubServer {
    url: String,
    hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl StubServer {
    fn start(expected_token: &str) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let hits = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let hits_bg = Arc::clone(&hits);
        let stop_bg = Arc::clone(&stop);
        let auth_header = format!("authorization: bearer {expected_token}");

        let handle = thread::spawn(move || {
            while !stop_bg.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(buf.get(..n).unwrap_or_default())
                            .to_ascii_lowercase();
                        hits_bg.fetch_add(1, Ordering::AcqRel);
                        let (status, body) = if req.contains(&auth_header) {
                            ("200 OK", r#"{"ok":true,"version":"0.1.0"}"#)
                        } else {
                            (
                                "401 Unauthorized",
                                r#"{"code":"unauthorized","message":"bad token"}"#,
                            )
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.flush();
                    }
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            url: format!("http://{addr}"),
            hits,
            stop,
            handle: Some(handle),
        })
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::Acquire)
    }
}

impl Drop for StubServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn temp_runtime_dir(label: &str) -> io::Result<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "crust-cli-e2e-{label}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

fn run_cli_with_timeout(
    args: &[&str],
    xdg_runtime_dir: &Path,
    timeout: Duration,
) -> Result<(ExitStatus, String, String), String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_crust-cli"))
        .args(args)
        .env_remove("CRUST_API_TOKEN")
        .env("XDG_RUNTIME_DIR", xdg_runtime_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("spawn crust-cli: {err}"))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "missing stdout pipe".to_owned())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "missing stderr pipe".to_owned())?;
    let stdout_reader = thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout_pipe.read_to_string(&mut s);
        s
    });
    let stderr_reader = thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr_pipe.read_to_string(&mut s);
        s
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child
            .try_wait()
            .map_err(|err| format!("try_wait crust-cli: {err}"))?
        {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "crust-cli subprocess timed out after {timeout:?} for args {args:?}"
                ));
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    };

    let stdout = stdout_reader
        .join()
        .map_err(|_| "stdout reader panicked".to_owned())?;
    let stderr = stderr_reader
        .join()
        .map_err(|_| "stderr reader panicked".to_owned())?;
    Ok((status, stdout, stderr))
}

#[test]
fn automatic_discovery_applies_trust_check_while_explicit_session_skips_it() {
    let server = StubServer::start("test-token").unwrap();
    let base = temp_runtime_dir("discovery-vs-explicit").unwrap();
    let crust_dir = base.join("crust");
    fs::create_dir_all(&crust_dir).unwrap();
    set_mode(&crust_dir, 0o770).unwrap();

    let session_file = crust_dir.join("session.json");
    let payload = format!(r#"{{"url":"{}","token":"test-token"}}"#, server.url);
    fs::write(&session_file, payload).unwrap();
    set_mode(&session_file, 0o600).unwrap();

    // 1. Automatic discovery refuses the group-writable directory and sends no request.
    let (status, stdout, stderr) =
        run_cli_with_timeout(&["health", "--json"], &base, Duration::from_secs(10)).unwrap();
    assert_eq!(status.code(), Some(1), "stdout={stdout} stderr={stderr}");
    assert!(
        stderr.contains("Refusing session file"),
        "expected refusal on stderr, got: {stderr}"
    );
    assert_eq!(server.hits(), 0);

    // 2. Explicit --session bypasses automatic discovery trust checks.
    let session_arg = session_file.to_str().unwrap();
    let (status, stdout, stderr) = run_cli_with_timeout(
        &["--session", session_arg, "health", "--json"],
        &base,
        Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(status.code(), Some(0), "stdout={stdout} stderr={stderr}");
    let json: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(json["ok"], true);
    assert_eq!(server.hits(), 1);

    // 3. Once the directory is tightened to 0700, automatic discovery succeeds.
    set_mode(&crust_dir, 0o700).unwrap();
    let (status, stdout, stderr) =
        run_cli_with_timeout(&["health", "--json"], &base, Duration::from_secs(10)).unwrap();
    assert_eq!(status.code(), Some(0), "stdout={stdout} stderr={stderr}");
    let json: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(json["ok"], true);
    assert_eq!(server.hits(), 2);

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn update_check_refuses_untrusted_discovered_session_without_network_fallback() {
    let base = temp_runtime_dir("update-check-refusal").unwrap();
    let crust_dir = base.join("crust");
    fs::create_dir_all(&crust_dir).unwrap();
    set_mode(&crust_dir, 0o700).unwrap();

    let session_file = crust_dir.join("session.json");
    fs::write(
        &session_file,
        r#"{"url":"http://127.0.0.1:9","token":"test-token"}"#,
    )
    .unwrap();
    set_mode(&session_file, 0o644).unwrap();

    let (status, stdout, stderr) = run_cli_with_timeout(
        &["update", "check", "--json"],
        &base,
        Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(status.code(), Some(1), "stdout={stdout} stderr={stderr}");
    assert!(
        stdout.is_empty(),
        "expected empty stdout on refusal, got: {stdout}"
    );
    assert!(
        stderr.contains("Refusing session file"),
        "expected refusal on stderr, got: {stderr}"
    );

    let _ = fs::remove_dir_all(&base);
}
