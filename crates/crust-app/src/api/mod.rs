//! Embedded loopback `OpenAPI` 3.1 HTTP/JSON server (`crust-api`) for desktop `crust-app`.

#[cfg(test)]
mod delegation_tests;
mod handlers;
mod http;
mod schema;
#[cfg(test)]
mod tests;

use std::fs;
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::json;
use uuid::Uuid;

use crate::state::PaintAppState;
use crate::updates;
use handlers::{OPENAPI_YAML, execute_command, parse_route, update_check_to_response};
use http::{ApiError, HttpResponse, is_authorized, read_request, write_response};
use schema::ApiCommand;

const BRIDGE_CAPACITY: usize = 32;
const BRIDGE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_CONCURRENT_WORKERS: usize = 16;

/// Discovery payload published at `$XDG_RUNTIME_DIR/crust/session.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    /// Base HTTP URL (`http://127.0.0.1:<port>`).
    pub url: String,
    /// High-entropy bearer token required on `/v1/*` routes.
    pub token: String,
    /// Process identifier of the running `crust` instance.
    pub pid: u32,
}

/// Optional configuration for starting [`ApiServerHandle`].
pub struct ApiConfig {
    /// Override destination path for `session.json` (`None` skips file writes when `write_session_file == false`).
    pub session_path: Option<PathBuf>,
    /// Whether to publish `session.json` on startup and delete it on shutdown.
    pub write_session_file: bool,
    /// Callback invoked immediately after queuing a UI bridge command (typically `ctx.request_repaint()`).
    pub repaint_waker: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            session_path: default_session_path(),
            write_session_file: true,
            repaint_waker: None,
        }
    }
}

struct BridgeRequest {
    command: ApiCommand,
    reply_tx: mpsc::SyncSender<HttpResponse>,
}

/// UI-thread side of the bounded API bridge, drained on each UI frame.
#[derive(Debug)]
pub struct ApiBridge {
    rx: mpsc::Receiver<BridgeRequest>,
}

impl ApiBridge {
    /// Processes all queued API requests synchronously against `state`.
    pub(crate) fn drain(&self, state: &mut PaintAppState) {
        while let Ok(req) = self.rx.try_recv() {
            let response = execute_command(state, req.command);
            let _ = req.reply_tx.send(response);
        }
    }
}

/// Handle controlling the lifetime of the embedded loopback HTTP/JSON server.
#[derive(Debug)]
pub struct ApiServerHandle {
    session: SessionInfo,
    session_path: Option<PathBuf>,
    shutdown: Arc<AtomicBool>,
    listen_addr: SocketAddr,
    join_handle: Option<JoinHandle<()>>,
}

impl ApiServerHandle {
    /// Starts the embedded loopback HTTP server using `$XDG_RUNTIME_DIR/crust/session.json`
    /// when available, returning both the server handle and the UI [`ApiBridge`].
    ///
    /// # Errors
    /// Returns an `io::Error` if binding `127.0.0.1:0` or spawning the listener thread fails.
    pub fn start_default(
        repaint_waker: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> io::Result<(Self, ApiBridge)> {
        let session_path = default_session_path();
        if session_path.is_none() {
            tracing::warn!("XDG_RUNTIME_DIR is unset; starting crust-api without session.json");
        }
        Self::start(ApiConfig {
            session_path,
            write_session_file: true,
            repaint_waker,
        })
    }

    /// Starts the embedded loopback HTTP server with explicit [`ApiConfig`].
    ///
    /// # Errors
    /// Returns an `io::Error` if binding `127.0.0.1:0`, creating `session.json`, or
    /// spawning the accept thread fails.
    pub fn start(config: ApiConfig) -> io::Result<(Self, ApiBridge)> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let listen_addr = listener.local_addr()?;
        let token = format!(
            "{:032x}{:032x}",
            Uuid::new_v4().as_u128(),
            Uuid::new_v4().as_u128()
        );
        let session = SessionInfo {
            url: format!("http://{listen_addr}"),
            token,
            pid: std::process::id(),
        };

        let session_path = match (config.write_session_file, config.session_path) {
            (true, Some(path)) => {
                write_session_file(&path, &session)?;
                Some(path)
            }
            _ => None,
        };

        let (tx, rx) = mpsc::sync_channel::<BridgeRequest>(BRIDGE_CAPACITY);
        let shutdown = Arc::new(AtomicBool::new(false));
        let active_workers = Arc::new(AtomicUsize::new(0));
        let shared = Arc::new(ServerContext {
            token: session.token.clone(),
            bridge_tx: tx,
            waker: config.repaint_waker,
            shutdown: Arc::clone(&shutdown),
            active_workers,
        });

        let join_handle = thread::Builder::new()
            .name("crust-api-accept".to_owned())
            .spawn(move || accept_loop(&listener, &shared))
            .inspect_err(|_| {
                if let Some(ref path) = session_path {
                    let _ = fs::remove_file(path);
                }
            })?;

        Ok((
            Self {
                session,
                session_path,
                shutdown,
                listen_addr,
                join_handle: Some(join_handle),
            },
            ApiBridge { rx },
        ))
    }

    /// Returns the live session URL, Bearer token, and process ID.
    #[must_use]
    pub const fn session(&self) -> &SessionInfo {
        &self.session
    }

    /// Returns the `session.json` file path written by this server, if any.
    #[must_use]
    pub fn session_path(&self) -> Option<&Path> {
        self.session_path.as_deref()
    }

    /// Stops the listener thread and removes `session.json` cleanly (idempotent).
    pub fn shutdown(&mut self) {
        if self.shutdown.swap(true, Ordering::AcqRel) && self.join_handle.is_none() {
            return;
        }
        if let Some(path) = self.session_path.take() {
            let _ = fs::remove_file(path);
        }
        let _ = TcpStream::connect_timeout(&self.listen_addr, Duration::from_millis(200));
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ApiServerHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct ServerContext {
    token: String,
    bridge_tx: mpsc::SyncSender<BridgeRequest>,
    waker: Option<Arc<dyn Fn() + Send + Sync>>,
    shutdown: Arc<AtomicBool>,
    active_workers: Arc<AtomicUsize>,
}

struct WorkerGuard {
    counter: Arc<AtomicUsize>,
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
}

fn accept_loop(listener: &TcpListener, shared: &Arc<ServerContext>) {
    while !shared.shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((mut stream, _)) => {
                if shared.shutdown.load(Ordering::Acquire) {
                    break;
                }
                let current = shared.active_workers.fetch_add(1, Ordering::AcqRel);
                if current >= MAX_CONCURRENT_WORKERS {
                    shared.active_workers.fetch_sub(1, Ordering::AcqRel);
                    let busy = ApiError::service_unavailable(
                        "server_busy",
                        "Too many concurrent API connections",
                    )
                    .into_response();
                    write_response(&mut stream, &busy);
                    continue;
                }
                let ctx = Arc::clone(shared);
                let guard = WorkerGuard {
                    counter: Arc::clone(&shared.active_workers),
                };
                if thread::Builder::new()
                    .name("crust-api-conn".to_owned())
                    .spawn(move || {
                        let _guard = guard;
                        handle_connection(stream, &ctx);
                    })
                    .is_err()
                {
                    // Guard drops cleanly when spawn fails before moving into the closure.
                }
            }
            Err(err) => {
                if shared.shutdown.load(Ordering::Acquire) {
                    break;
                }
                tracing::warn!("crust-api accept error: {err}");
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn handle_connection(mut stream: TcpStream, ctx: &ServerContext) {
    let response = match read_request(&stream) {
        Ok(req) => dispatch_request(req.method.as_str(), req.path.as_str(), &req, ctx),
        Err(err) => err.into_response(),
    };
    write_response(&mut stream, &response);
}

fn dispatch_request(
    method: &str,
    path: &str,
    req: &http::HttpRequest,
    ctx: &ServerContext,
) -> HttpResponse {
    if path == "/openapi.yaml" {
        return if method == "GET" {
            HttpResponse::ok_yaml(OPENAPI_YAML.as_bytes())
        } else {
            ApiError::method_not_allowed("GET").into_response()
        };
    }

    if path.starts_with("/v1/") && !is_authorized(req.authorization.as_deref(), &ctx.token) {
        return ApiError::unauthorized("Missing or invalid Bearer token").into_response();
    }

    if path == "/v1/updates/check" {
        if ctx.shutdown.load(Ordering::Acquire) {
            return ApiError::service_unavailable(
                "bridge_closed",
                "Crust UI bridge is shutting down",
            )
            .into_response();
        }
        return if method == "GET" {
            update_check_to_response(updates::check_for_updates_blocking())
        } else {
            ApiError::method_not_allowed("GET").into_response()
        };
    }

    let command = match parse_route(method, path, &req.body) {
        Ok(cmd) => cmd,
        Err(err) => return err.into_response(),
    };

    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    match ctx.bridge_tx.try_send(BridgeRequest { command, reply_tx }) {
        Ok(()) => {
            if let Some(ref waker) = ctx.waker {
                waker();
            }
        }
        Err(mpsc::TrySendError::Full(_)) => {
            return ApiError::service_unavailable(
                "bridge_busy",
                "UI command queue is full; retry shortly",
            )
            .into_response();
        }
        Err(mpsc::TrySendError::Disconnected(_)) => {
            return ApiError::service_unavailable(
                "bridge_closed",
                "Crust UI bridge is shutting down",
            )
            .into_response();
        }
    }

    reply_rx.recv_timeout(BRIDGE_TIMEOUT).unwrap_or_else(|_| {
        ApiError::service_unavailable("bridge_timeout", "Timed out waiting for Crust UI frame")
            .into_response()
    })
}

#[cfg(unix)]
fn current_uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").ok().map(|meta| meta.uid())
}

#[cfg(not(unix))]
const fn current_uid() -> Option<u32> {
    None
}

pub(super) fn resolve_session_path(
    xdg_runtime_dir: Option<&std::ffi::OsStr>,
    uid: Option<u32>,
) -> Option<PathBuf> {
    if let Some(runtime_dir) = xdg_runtime_dir
        && !runtime_dir.is_empty()
    {
        return Some(
            PathBuf::from(runtime_dir)
                .join("crust")
                .join("session.json"),
        );
    }
    let resolved_uid = uid?;
    Some(
        PathBuf::from(format!("/tmp/crust-runtime-{resolved_uid}"))
            .join("crust")
            .join("session.json"),
    )
}

fn default_session_path() -> Option<PathBuf> {
    resolve_session_path(
        std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
        current_uid(),
    )
}

#[cfg(unix)]
fn ensure_private_fallback_base(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let Some(crust_dir) = path.parent() else {
        return Ok(());
    };
    let Some(base) = crust_dir.parent() else {
        return Ok(());
    };
    if !base
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("crust-runtime-"))
    {
        return Ok(());
    }
    let Some(uid) = current_uid() else {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "cannot establish current user id for fallback runtime directory",
        ));
    };
    match std::fs::symlink_metadata(base) {
        Ok(meta) => {
            if !meta.file_type().is_dir() || meta.uid() != uid {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "refusing untrusted fallback runtime directory",
                ));
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            std::fs::create_dir(base)?;
        }
        Err(err) => return Err(err),
    }
    std::fs::set_permissions(base, std::fs::Permissions::from_mode(0o700))
}

fn write_session_file(path: &Path, session: &SessionInfo) -> io::Result<()> {
    #[cfg(unix)]
    ensure_private_fallback_base(path)?;
    let payload = json!({
        "url": session.url,
        "token": session.token,
        "pid": session.pid,
    });
    let serialized = serde_json::to_vec_pretty(&payload)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    crate::preferences::write_private_atomic_file(
        path,
        &serialized,
        "session",
        false,
        crate::preferences::DirPrivacy::Required,
    )
}
