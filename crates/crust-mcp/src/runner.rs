//! Bounded direct-argv subprocess execution for `crust-cli`.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);
const POLL_INTERVAL: Duration = Duration::from_millis(5);
const MAX_CAPTURE_BYTES: usize = 16 * 1024 * 1024;

/// Configuration controlling how `crust-mcp` invokes `crust-cli`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliConfig {
    /// Executable name or filesystem path of the `crust-cli` binary.
    pub cli_bin: PathBuf,
    /// Optional default PNG path forwarded via `--file <path>` when a tool omits `file`.
    pub default_file: Option<String>,
    /// Optional default `session.json` path forwarded via `--session <path>`.
    pub default_session: Option<String>,
    /// Optional default loopback server URL forwarded via `--url <url>`.
    pub default_url: Option<String>,
    /// Optional default Bearer token forwarded via `--token <token>`.
    pub default_token: Option<String>,
    /// Maximum wall-clock duration allowed for a single `crust-cli` invocation.
    pub timeout: Duration,
}

impl Default for CliConfig {
    fn default() -> Self {
        Self {
            cli_bin: PathBuf::from("crust-cli"),
            default_file: None,
            default_session: None,
            default_url: None,
            default_token: None,
            timeout: DEFAULT_TIMEOUT,
        }
    }
}

/// Captured result of one bounded `crust-cli` invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliResult {
    /// Process exit code (non-zero indicates CLI usage, API, I/O, or runtime error).
    pub exit_code: i32,
    /// Captured UTF-8 stdout emitted by `crust-cli`.
    pub stdout: String,
    /// Captured UTF-8 stderr emitted by `crust-cli`.
    pub stderr: String,
}

/// Abstraction over running `crust-cli` with explicit argv vectors (no shell).
pub trait CliRunner {
    /// Executes `crust-cli` with the given argument vector.
    ///
    /// # Errors
    /// Returns an error if spawning, pipe draining, or timeout enforcement fails.
    fn run(&self, argv: &[String]) -> Result<CliResult, String>;

    /// Returns `true` when the runner injects a default `--file` target if no per-call
    /// `--file` argument is supplied.
    fn has_default_file(&self) -> bool {
        false
    }
}

/// Production [`CliRunner`] spawning `crust-cli` directly with `Command::new`.
#[derive(Debug, Clone, Default)]
pub struct SubprocessRunner {
    config: CliConfig,
}

impl SubprocessRunner {
    /// Constructs a runner with the supplied CLI configuration.
    #[must_use]
    pub const fn new(config: CliConfig) -> Self {
        Self { config }
    }

    /// Returns the active CLI configuration.
    #[must_use]
    pub const fn config(&self) -> &CliConfig {
        &self.config
    }

    fn build_full_argv(&self, argv: &[String]) -> Vec<String> {
        let mut full = Vec::with_capacity(argv.len().saturating_add(8));
        let has_file_override = argv.iter().any(|arg| arg == "--file");
        let skip_default_file = matches!(
            argv.first().map(String::as_str),
            Some("health" | "version" | "update" | "openapi")
        );
        let using_default_file =
            !has_file_override && !skip_default_file && self.config.default_file.is_some();
        if using_default_file && let Some(ref file) = self.config.default_file {
            full.push("--file".to_owned());
            full.push(file.clone());
        }
        if !(has_file_override || using_default_file) {
            if let Some(ref session) = self.config.default_session {
                full.push("--session".to_owned());
                full.push(session.clone());
            }
            if let Some(ref url) = self.config.default_url {
                full.push("--url".to_owned());
                full.push(url.clone());
            }
            if let Some(ref token) = self.config.default_token {
                full.push("--token".to_owned());
                full.push(token.clone());
            }
        }
        full.extend(argv.iter().cloned());
        full
    }
}

impl CliRunner for SubprocessRunner {
    fn has_default_file(&self) -> bool {
        self.config.default_file.is_some()
    }

    fn run(&self, argv: &[String]) -> Result<CliResult, String> {
        let full_argv = self.build_full_argv(argv);
        let mut child = Command::new(&self.config.cli_bin)
            .args(&full_argv)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| format!("Failed spawning '{}': {err}", self.config.cli_bin.display()))?;

        let stdout_handle = child.stdout.take().map(spawn_bounded_reader);
        let stderr_handle = child.stderr.take().map(spawn_bounded_reader);

        let status = wait_with_timeout(&mut child, self.config.timeout)?;
        let stdout = finish_reader(stdout_handle, "stdout")?;
        let stderr = finish_reader(stderr_handle, "stderr")?;
        let exit_code = status.code().unwrap_or(1);

        Ok(CliResult {
            exit_code,
            stdout,
            stderr,
        })
    }
}

fn spawn_bounded_reader<R: Read + Send + 'static>(
    mut pipe: R,
) -> thread::JoinHandle<Result<String, String>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let mut limited = (&mut pipe).take((MAX_CAPTURE_BYTES as u64).saturating_add(1));
        limited
            .read_to_end(&mut buf)
            .map_err(|err| format!("Failed reading subprocess output: {err}"))?;
        if buf.len() > MAX_CAPTURE_BYTES {
            return Err("Subprocess output exceeded 16 MiB limit".to_owned());
        }
        Ok(String::from_utf8_lossy(&buf).into_owned())
    })
}

fn finish_reader(
    handle: Option<thread::JoinHandle<Result<String, String>>>,
    stream_name: &str,
) -> Result<String, String> {
    let Some(join) = handle else {
        return Ok(String::new());
    };
    join.join()
        .map_err(|_| format!("Subprocess {stream_name} reader thread panicked"))?
}

fn wait_with_timeout(
    child: &mut Child,
    timeout: Duration,
) -> Result<std::process::ExitStatus, String> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "crust-cli timed out after {} ms",
                        timeout.as_millis()
                    ));
                }
                thread::sleep(POLL_INTERVAL);
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Failed waiting on crust-cli: {err}"));
            }
        }
    }
}
