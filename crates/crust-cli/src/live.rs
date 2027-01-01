//! Live loopback `OpenAPI` HTTP/JSON client, session discovery, and release metadata.

use std::cmp::Ordering;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crust_core::{BrushTip, ImageTransform, MAX_PNG_FILE_BYTES};
use serde_json::{Value, json};

use crate::cli::{Command, GlobalOpts, format_color_hex};

/// Embedded `OpenAPI` 3.1 YAML specification matching `crust-app`.
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) const OPENAPI_YAML: &str = include_str!("../../../openapi/crust-api.yaml");

const REPO_URL: &str = env!("CARGO_PKG_REPOSITORY");
const RELEASES_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
const WIKI_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/wiki");
const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/LesserLasagna/Crust/releases/latest";
const MAX_HTTP_BODY_BYTES: u64 = 16 * 1024 * 1024;
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) struct RuntimeError(pub(crate) String);

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum CliOutput {
    Json(Value),
    Text(String),
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SessionCreds {
    url: String,
    token: String,
}

fn running_version() -> &'static str {
    crust_core::version::release_version()
}

#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn version_metadata_json() -> Value {
    json!({
        "version": running_version(),
        "license": env!("CARGO_PKG_LICENSE"),
        "target": format!("{} / {}", std::env::consts::OS, std::env::consts::ARCH),
        "repository_url": REPO_URL,
        "releases_url": RELEASES_URL,
        "wiki_url": WIKI_URL,
    })
}

#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn format_png_output(
    bytes: Vec<u8>,
    out_path: Option<&Path>,
    json_mode: bool,
) -> Result<CliOutput, RuntimeError> {
    if let Some(dest) = out_path {
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_PNG_FILE_BYTES {
            return Err(RuntimeError(format!(
                "PNG file exceeds maximum supported size of {MAX_PNG_FILE_BYTES} bytes"
            )));
        }
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|err| {
                RuntimeError(format!("Failed creating {}: {err}", parent.display()))
            })?;
        }
        fs::write(dest, &bytes)
            .map_err(|err| RuntimeError(format!("Failed writing {}: {err}", dest.display())))?;
        Ok(CliOutput::Json(json!({
            "ok": true,
            "path": dest.display().to_string(),
            "bytes": bytes.len(),
        })))
    } else if json_mode {
        Ok(CliOutput::Json(json!({
            "ok": true,
            "bytes": bytes.len(),
            "png_base64": encode_base64(&bytes),
        })))
    } else {
        Ok(CliOutput::Bytes(bytes))
    }
}

/// Encodes `input` using standard RFC 4648 base64 (`=` padded).
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = usize::from(chunk.first().copied().unwrap_or(0));
        let b1 = usize::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = usize::from(chunk.get(2).copied().unwrap_or(0));
        let triple = (b0 << 16) | (b1 << 8) | b2;

        let idx0 = (triple >> 18) & 0x3F;
        let idx1 = (triple >> 12) & 0x3F;
        let idx2 = (triple >> 6) & 0x3F;
        let idx3 = triple & 0x3F;

        out.push(char::from(TABLE.get(idx0).copied().unwrap_or(b'A')));
        out.push(char::from(TABLE.get(idx1).copied().unwrap_or(b'A')));
        if chunk.len() > 1 {
            out.push(char::from(TABLE.get(idx2).copied().unwrap_or(b'A')));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(TABLE.get(idx3).copied().unwrap_or(b'A')));
        } else {
            out.push('=');
        }
    }
    out
}

#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn resolve_session_path(
    xdg_runtime_dir: Option<&std::ffi::OsStr>,
    uid: Option<u32>,
) -> Option<PathBuf> {
    if let Some(dir) = xdg_runtime_dir
        && !dir.is_empty()
    {
        return Some(PathBuf::from(dir).join("crust").join("session.json"));
    }
    let resolved_uid = uid?;
    Some(
        PathBuf::from(format!("/tmp/crust-runtime-{resolved_uid}"))
            .join("crust")
            .join("session.json"),
    )
}

fn default_session_path() -> Option<PathBuf> {
    #[cfg(unix)]
    let uid = current_uid();
    #[cfg(not(unix))]
    let uid = None;
    resolve_session_path(std::env::var_os("XDG_RUNTIME_DIR").as_deref(), uid)
}

/// Returns the effective user id when the platform exposes it without `unsafe`
/// (the owner of `/proc/self` on Linux). Because `unsafe_code` is forbidden,
/// Unix systems without `/proc` return `None` and fail closed on automatic
/// discovery; explicit `--session` or `--url` remains available.
#[cfg(unix)]
fn current_uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata("/proc/self").ok().map(|meta| meta.uid())
}

/// Typed failure returned by [`read_trusted_discovery`] so callers distinguish
/// a refused untrusted session file from an ordinary read error without
/// matching on formatted message text.
#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) enum DiscoveryError {
    /// The discovered directory or file failed the trust check.
    Refused(RuntimeError),
    /// The discovered file could not be opened or read.
    Unreadable(RuntimeError),
}

enum SessionResolveError {
    #[cfg(unix)]
    Refused(RuntimeError),
    Other(RuntimeError),
}

impl SessionResolveError {
    fn into_runtime(self) -> RuntimeError {
        match self {
            #[cfg(unix)]
            Self::Refused(err) => err,
            Self::Other(err) => err,
        }
    }
}

/// Reads an automatically discovered session file only when it can only have been
/// written by the current user `owner`: its directory must be a plain directory
/// (not a symlink) that `owner` owns and group and others cannot write, and the
/// file a regular file with mode `0600` owned by `owner`. Refuses when `owner`
/// is unknown.
///
/// The ownership and mode checks run on the opened file handle the bytes are read
/// from, so replacing the path after the check cannot substitute another file. A
/// file planted through a shared or symlinked directory would otherwise redirect
/// live commands, with their payloads, to another user's endpoint.
#[cfg(unix)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn read_trusted_discovery(
    path: &Path,
    owner: Option<u32>,
) -> Result<Vec<u8>, DiscoveryError> {
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;

    let untrusted = |what: &str| {
        DiscoveryError::Refused(RuntimeError(format!(
            "Refusing session file {}: {what}; start desktop crust again or pass --session/--url",
            path.display()
        )))
    };
    let Some(uid) = owner else {
        return Err(untrusted("the current user cannot be established"));
    };
    let check_trusted_dir = |dir: &Path| -> Result<(), DiscoveryError> {
        if let Ok(meta) = fs::symlink_metadata(dir) {
            if !meta.file_type().is_dir() {
                return Err(untrusted("its directory is a symlink or not a directory"));
            }
            if meta.uid() != uid {
                return Err(untrusted("its directory belongs to another user"));
            }
            if meta.mode() & 0o022 != 0 {
                return Err(untrusted("its directory is writable by other users"));
            }
        }
        Ok(())
    };
    // A missing directory or file is reported by the open below.
    if let Some(parent) = path.parent() {
        check_trusted_dir(parent)?;
        if let Some(runtime_base) = parent.parent()
            && runtime_base
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("crust-runtime-"))
        {
            check_trusted_dir(runtime_base)?;
        }
    }
    // Checked before opening so a symlink is never followed and a FIFO never blocks.
    if fs::symlink_metadata(path).is_ok_and(|meta| !meta.file_type().is_file()) {
        return Err(untrusted("it is a symlink or not a regular file"));
    }
    let file = fs::File::open(path)
        .map_err(|err| DiscoveryError::Unreadable(unreadable_session(path, &err)))?;
    let meta = file
        .metadata()
        .map_err(|err| DiscoveryError::Unreadable(unreadable_session(path, &err)))?;
    if !meta.file_type().is_file() {
        return Err(untrusted("it is a symlink or not a regular file"));
    }
    if meta.uid() != uid {
        return Err(untrusted("it belongs to another user"));
    }
    if meta.mode() & 0o777 != 0o600 {
        return Err(untrusted("its permissions are not 0600"));
    }
    let mut bytes = Vec::new();
    // One byte past the cap tells an oversized file from one that fits.
    file.take(MAX_SESSION_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| DiscoveryError::Unreadable(unreadable_session(path, &err)))?;
    if bytes.len() as u64 > MAX_SESSION_BYTES {
        return Err(untrusted("it is larger than a session file can be"));
    }
    Ok(bytes)
}

/// Upper bound on the bytes read from a discovered session file.
#[cfg(unix)]
const MAX_SESSION_BYTES: u64 = 64 * 1024;

fn unreadable_session(path: &Path, err: &std::io::Error) -> RuntimeError {
    RuntimeError(format!(
        "Cannot read session file {} ({err}); start desktop crust or pass --session/--url",
        path.display()
    ))
}

fn parse_session(path: &Path, bytes: &[u8]) -> Result<SessionCreds, RuntimeError> {
    let val: Value = serde_json::from_slice(bytes).map_err(|err| {
        RuntimeError(format!(
            "Malformed session.json at {}: {err}",
            path.display()
        ))
    })?;
    let url = val
        .get("url")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RuntimeError(format!("Missing 'url' in {}", path.display())))?;
    let token = val
        .get("token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RuntimeError(format!("Missing 'token' in {}", path.display())))?;
    Ok(SessionCreds {
        url: url.trim_end_matches('/').to_owned(),
        token: token.to_owned(),
    })
}

fn resolve_session(opts: &GlobalOpts) -> Result<SessionCreds, SessionResolveError> {
    let env_token = std::env::var("CRUST_API_TOKEN")
        .ok()
        .filter(|s| !s.is_empty());
    let token_override = opts.token.clone().or(env_token);

    if let Some(ref url) = opts.url {
        let token = token_override.ok_or_else(|| {
            SessionResolveError::Other(RuntimeError(
                "Using --url requires --token <bearer> or CRUST_API_TOKEN".to_owned(),
            ))
        })?;
        return Ok(SessionCreds {
            url: url.trim_end_matches('/').to_owned(),
            token,
        });
    }

    let (path, bytes) = if let Some(explicit) = opts.session.clone() {
        // `--session` is the user's explicit choice and is read as given.
        let bytes = fs::read(&explicit)
            .map_err(|err| SessionResolveError::Other(unreadable_session(&explicit, &err)))?;
        (explicit, bytes)
    } else {
        let discovered = default_session_path().ok_or_else(|| {
            SessionResolveError::Other(RuntimeError(
                "XDG_RUNTIME_DIR is unset and neither --session nor --url/--file was supplied"
                    .to_owned(),
            ))
        })?;
        #[cfg(unix)]
        let bytes =
            read_trusted_discovery(&discovered, current_uid()).map_err(|err| match err {
                DiscoveryError::Refused(inner) => SessionResolveError::Refused(inner),
                DiscoveryError::Unreadable(inner) => SessionResolveError::Other(inner),
            })?;
        #[cfg(not(unix))]
        let bytes = fs::read(&discovered)
            .map_err(|err| SessionResolveError::Other(unreadable_session(&discovered, &err)))?;
        (discovered, bytes)
    };
    let mut creds = parse_session(&path, &bytes).map_err(SessionResolveError::Other)?;
    if let Some(tok) = token_override {
        creds.token = tok;
    }
    Ok(creds)
}

fn build_local_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .new_agent()
}

fn build_network_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(3)
        .build()
        .new_agent()
}

fn send_http(
    creds: &SessionCreds,
    method: &str,
    path: &str,
    payload: Option<&Value>,
) -> Result<(u16, Vec<u8>), RuntimeError> {
    let url = format!("{}{}", creds.url, path);
    let agent = build_local_agent();
    let resp = match method {
        "GET" => agent
            .get(&url)
            .header("Authorization", &format!("Bearer {}", creds.token))
            .call(),
        "POST" => {
            let body = payload
                .map_or_default(|v| serde_json::to_vec(v).unwrap_or_else(|_| b"{}".to_vec()));
            agent
                .post(&url)
                .header("Authorization", &format!("Bearer {}", creds.token))
                .header("Content-Type", "application/json")
                .send(&body)
        }
        _ => return Err(RuntimeError(format!("Unsupported HTTP method {method}"))),
    }
    .map_err(|err| RuntimeError(format!("HTTP request to {url} failed: {err}")))?;

    let status = resp.status().as_u16();
    let body = resp
        .into_body()
        .with_config()
        .limit(MAX_HTTP_BODY_BYTES)
        .read_to_vec()
        .map_err(|err| RuntimeError(format!("Failed reading response from {url}: {err}")))?;
    Ok((status, body))
}

const fn transform_str(op: ImageTransform) -> &'static str {
    match op {
        ImageTransform::FlipHorizontal => "flip_horizontal",
        ImageTransform::FlipVertical => "flip_vertical",
        ImageTransform::Rotate90Cw => "rotate_90_cw",
        ImageTransform::Rotate90Ccw => "rotate_90_ccw",
        ImageTransform::Rotate180 => "rotate_180",
        ImageTransform::InvertColors => "invert_colors",
    }
}

fn canvas_request(cmd: &Command) -> Option<(&'static str, &'static str, Option<Value>)> {
    match cmd {
        Command::CanvasPng { .. } => Some(("GET", "/v1/canvas/png", None)),
        Command::CanvasNew(spec) => {
            let mut obj = json!({"width": spec.width, "height": spec.height});
            if let (Some(c), Some(m)) = (spec.fill, obj.as_object_mut()) {
                m.insert("fill".to_owned(), Value::String(format_color_hex(c)));
            }
            Some(("POST", "/v1/canvas/new", Some(obj)))
        }
        Command::CanvasOpen(path) => Some(("POST", "/v1/canvas/open", Some(json!({"path": path})))),
        Command::CanvasPlace { path, at, commit } => {
            let mut obj = json!({"path": path, "commit": commit});
            if let (Some(p), Some(m)) = (at, obj.as_object_mut()) {
                m.insert("at".to_owned(), json!({"x": p.x, "y": p.y}));
            }
            Some(("POST", "/v1/canvas/place", Some(obj)))
        }
        Command::CanvasSave(path) => {
            let body = path
                .as_ref()
                .map_or_else(|| json!({}), |p| json!({"path": p}));
            Some(("POST", "/v1/canvas/save", Some(body)))
        }
        Command::CanvasResize {
            width,
            height,
            mode,
            fill,
        } => {
            let mut obj = json!({"width": width, "height": height, "mode": mode.as_str()});
            if let (Some(c), Some(m)) = (fill, obj.as_object_mut()) {
                m.insert("fill".to_owned(), Value::String(format_color_hex(*c)));
            }
            Some(("POST", "/v1/canvas/resize", Some(obj)))
        }
        Command::CanvasClear(fill) => {
            let body = fill.map_or_else(|| json!({}), |c| json!({"fill": format_color_hex(c)}));
            Some(("POST", "/v1/canvas/clear", Some(body)))
        }
        _ => None,
    }
}

fn draw_request(cmd: &Command) -> Option<(&'static str, &'static str, Option<Value>)> {
    match cmd {
        Command::DrawStroke(spec) => {
            let pts: Vec<Value> = spec
                .points
                .iter()
                .map(|p| json!({"x": p.x, "y": p.y}))
                .collect();
            let mut obj = json!({"tool": spec.tool.as_str(), "size": spec.size, "points": pts});
            if let Some(m) = obj.as_object_mut() {
                if spec.tip != BrushTip::Round {
                    m.insert(
                        "tip".to_owned(),
                        Value::String(spec.tip.as_str().to_owned()),
                    );
                }
                if let Some(c) = spec.color {
                    m.insert("color".to_owned(), Value::String(format_color_hex(c)));
                }
            }
            Some(("POST", "/v1/draw/stroke", Some(obj)))
        }
        Command::DrawShape(spec) => {
            let mut obj = json!({
                "kind": spec.kind.as_str(),
                "from": {"x": spec.from.x, "y": spec.from.y},
                "to": {"x": spec.to.x, "y": spec.to.y},
                "fill_mode": spec.fill_mode.as_str(),
                "thickness": spec.thickness,
            });
            if let Some(m) = obj.as_object_mut() {
                if let Some(c) = spec.color {
                    m.insert("color".to_owned(), Value::String(format_color_hex(c)));
                }
                if let Some(fc) = spec.fill_color {
                    m.insert("fill_color".to_owned(), Value::String(format_color_hex(fc)));
                }
            }
            Some(("POST", "/v1/draw/shape", Some(obj)))
        }
        Command::DrawFill { x, y, color } => {
            let mut obj = json!({"x": x, "y": y});
            if let (Some(c), Some(m)) = (color, obj.as_object_mut()) {
                m.insert("color".to_owned(), Value::String(format_color_hex(*c)));
            }
            Some(("POST", "/v1/draw/fill", Some(obj)))
        }
        Command::DrawText(spec) => {
            let mut obj = json!({"x": spec.x, "y": spec.y, "text": spec.text, "scale": spec.scale});
            if let Some(m) = obj.as_object_mut() {
                if let Some(c) = spec.color {
                    m.insert("color".to_owned(), Value::String(format_color_hex(c)));
                }
                if spec.align != crust_core::TextAlign::Left {
                    m.insert(
                        "align".to_owned(),
                        Value::String(spec.align.as_str().to_owned()),
                    );
                }
                if spec.outline_width > 0 {
                    m.insert("outline_width".to_owned(), json!(spec.outline_width));
                }
                if let Some(oc) = spec.outline_color {
                    m.insert(
                        "outline_color".to_owned(),
                        Value::String(format_color_hex(oc)),
                    );
                }
            }
            Some(("POST", "/v1/draw/text", Some(obj)))
        }
        Command::DrawEyedropper { x, y, slot } => Some((
            "POST",
            "/v1/draw/eyedropper",
            Some(json!({"x": x, "y": y, "slot": slot.as_str()})),
        )),
        _ => None,
    }
}

fn select_request(cmd: &Command) -> Option<(&'static str, &'static str, Option<Value>)> {
    match cmd {
        Command::SelectSet {
            x,
            y,
            width,
            height,
        } => Some((
            "POST",
            "/v1/selection/set",
            Some(json!({"x": x, "y": y, "width": width, "height": height})),
        )),
        Command::SelectMove { dx, dy } => Some((
            "POST",
            "/v1/selection/move",
            Some(json!({"dx": dx, "dy": dy})),
        )),
        Command::SelectCommit => Some(("POST", "/v1/selection/commit", None)),
        Command::SelectCancel => Some(("POST", "/v1/selection/cancel", None)),
        Command::SelectCut => Some(("POST", "/v1/selection/cut", None)),
        Command::SelectCopy => Some(("POST", "/v1/selection/copy", None)),
        Command::SelectPaste {
            at,
            width,
            height,
            alpha,
        } => {
            let mut body = json!({});
            if let Some(m) = body.as_object_mut() {
                if let Some(p) = at {
                    m.insert("at".to_owned(), json!({"x": p.x, "y": p.y}));
                }
                if let (Some(w), Some(h)) = (width, height) {
                    m.insert("width".to_owned(), json!(w));
                    m.insert("height".to_owned(), json!(h));
                }
                if *alpha {
                    m.insert("alpha".to_owned(), json!(true));
                }
            }
            Some(("POST", "/v1/selection/paste", Some(body)))
        }
        Command::SelectResize { width, height } => Some((
            "POST",
            "/v1/selection/resize",
            Some(json!({"width": width, "height": height})),
        )),
        Command::SelectDelete => Some(("POST", "/v1/selection/delete", None)),
        Command::SelectCrop => Some(("POST", "/v1/selection/crop", None)),
        _ => None,
    }
}

#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn command_to_request(
    cmd: &Command,
) -> Option<(&'static str, &'static str, Option<Value>)> {
    match cmd {
        Command::Health => Some(("GET", "/v1/health", None)),
        Command::State => Some(("GET", "/v1/state", None)),
        Command::UpdateCheck => Some(("GET", "/v1/updates/check", None)),
        Command::Transform { operation, target } => Some((
            "POST",
            "/v1/transform",
            Some(json!({"operation": transform_str(*operation), "target": target.as_str()})),
        )),
        Command::HistoryUndo { steps } => {
            Some(("POST", "/v1/history/undo", Some(json!({"steps": steps}))))
        }
        Command::HistoryRedo { steps } => {
            Some(("POST", "/v1/history/redo", Some(json!({"steps": steps}))))
        }
        Command::ViewZoomFactor { factor } => {
            Some(("POST", "/v1/view/zoom", Some(json!({"factor": factor}))))
        }
        Command::ViewZoomStep { step } => Some((
            "POST",
            "/v1/view/zoom",
            Some(json!({"step": step.as_str()})),
        )),
        _ => canvas_request(cmd)
            .or_else(|| draw_request(cmd))
            .or_else(|| select_request(cmd)),
    }
}

/// Executes `cmd` against a live `crust` HTTP session.
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn execute_live(cmd: &Command, opts: &GlobalOpts) -> Result<CliOutput, RuntimeError> {
    let creds = resolve_session(opts).map_err(SessionResolveError::into_runtime)?;
    let (method, path, payload) = command_to_request(cmd)
        .ok_or_else(|| RuntimeError("Internal dispatch error: non-live command".to_owned()))?;
    let (status, body) = send_http(&creds, method, path, payload.as_ref())?;
    if status != 200 {
        let msg = serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|v| {
                let code = v.get("code").and_then(Value::as_str).unwrap_or("api_error");
                let text = v.get("message").and_then(Value::as_str)?;
                Some(format!("HTTP {status} ({code}): {text}"))
            })
            .unwrap_or_else(|| format!("HTTP {status}: {}", String::from_utf8_lossy(&body)));
        return Err(RuntimeError(msg));
    }

    if let Command::CanvasPng { out } = cmd {
        return format_png_output(body, out.as_deref(), opts.json);
    }

    let json_val: Value = serde_json::from_slice(&body)
        .map_err(|err| RuntimeError(format!("Invalid JSON response from {path}: {err}")))?;
    Ok(CliOutput::Json(json_val))
}

/// Executes explicit `crust-cli update check` via live session when targeted/running,
/// falling back to a direct GitHub `releases/latest` check otherwise.
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn execute_update_check(opts: &GlobalOpts) -> Result<CliOutput, RuntimeError> {
    if opts.url.is_some() || opts.session.is_some() {
        return execute_live(&Command::UpdateCheck, opts);
    }
    let session = if opts.file.is_none() {
        match resolve_session(opts) {
            // An untrusted discovery file is reported, never silently bypassed.
            #[cfg(unix)]
            Err(SessionResolveError::Refused(err)) => return Err(err),
            other => other.ok(),
        }
    } else {
        None
    };
    if let Some(creds) = session
        && let Ok((200, body)) = send_http(&creds, "GET", "/v1/updates/check", None)
        && let Ok(val) = serde_json::from_slice::<Value>(&body)
    {
        return Ok(CliOutput::Json(val));
    }
    let val = check_updates_at_url(LATEST_RELEASE_API_URL)?;
    Ok(CliOutput::Json(val))
}

/// Queries a GitHub Releases API JSON endpoint directly and returns `UpdateCheckResponse` JSON.
#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn check_updates_at_url(url: &str) -> Result<Value, RuntimeError> {
    let current = running_version();
    let agent = build_network_agent();
    let resp = agent
        .get(url)
        .header("User-Agent", &format!("crust-cli/{current}"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|err| RuntimeError(format!("Update check request failed: {err}")))?;
    let status = resp.status().as_u16();
    let body = resp
        .into_body()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .map_err(|err| RuntimeError(format!("Failed reading update metadata: {err}")))?;
    if status != 200 {
        return Err(RuntimeError(format!("Update check returned HTTP {status}")));
    }
    parse_release_update_json(current, &body)
}

#[expect(
    clippy::redundant_pub_crate,
    reason = "crate enforces rustc unreachable_pub"
)]
pub(crate) fn parse_release_update_json(
    current_raw: &str,
    json_body: &str,
) -> Result<Value, RuntimeError> {
    let parsed: Value = serde_json::from_str(json_body)
        .map_err(|err| RuntimeError(format!("Invalid release metadata JSON: {err}")))?;
    let tag_name = parsed
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| RuntimeError("Release metadata missing tag_name".to_owned()))?;

    let current = parse_semver(current_raw)?;
    let latest = parse_semver(tag_name)?;
    let update_available = latest.cmp_semver(&current) == Ordering::Greater;
    let prefix = format!("{REPO_URL}/releases/");
    let release_url = parsed
        .get("html_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| {
            u.starts_with(&prefix) && !u.chars().any(|c| c.is_control() || c.is_whitespace())
        })
        .unwrap_or(RELEASES_URL);

    let mut obj = json!({
        "current_version": current.canonical(),
        "latest_version": latest.canonical(),
        "update_available": update_available,
        "release_url": release_url,
    });
    if update_available && let Some(map) = obj.as_object_mut() {
        let release_name = parsed
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(tag_name);
        map.insert(
            "release_name".to_owned(),
            Value::String(release_name.to_owned()),
        );
        if let Some(notes) = parsed
            .get("body")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let truncated: String = notes.chars().take(360).collect();
            map.insert("notes_excerpt".to_owned(), Value::String(truncated));
        }
    }
    Ok(obj)
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedSemVer {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<String>,
}

impl ParsedSemVer {
    fn canonical(&self) -> String {
        if self.prerelease.is_empty() {
            format!("{}.{}.{}", self.major, self.minor, self.patch)
        } else {
            format!(
                "{}.{}.{}-{}",
                self.major,
                self.minor,
                self.patch,
                self.prerelease.join(".")
            )
        }
    }

    fn cmp_semver(&self, other: &Self) -> Ordering {
        let core =
            (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if core != Ordering::Equal {
            return core;
        }
        match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => compare_pre_slices(&self.prerelease, &other.prerelease),
        }
    }
}

fn compare_pre_slices(left: &[String], right: &[String]) -> Ordering {
    for (a, b) in left.iter().zip(right.iter()) {
        let ord = match (a.parse::<u64>(), b.parse::<u64>()) {
            (Ok(na), Ok(nb)) => na.cmp(&nb),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => a.cmp(b),
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    left.len().cmp(&right.len())
}

fn parse_semver(raw: &str) -> Result<ParsedSemVer, RuntimeError> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let no_build = stripped
        .split_once('+')
        .map_or(stripped, |(before, _)| before);
    let (core, pre_opt) = no_build
        .split_once('-')
        .map_or((no_build, None), |(c, p)| (c, Some(p)));
    let mut nums = core.split('.');
    let major = nums
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| RuntimeError(format!("Invalid SemVer '{trimmed}'")))?;
    let minor = nums
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| RuntimeError(format!("Invalid SemVer '{trimmed}'")))?;
    let patch = nums
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| RuntimeError(format!("Invalid SemVer '{trimmed}'")))?;
    if nums.next().is_some() {
        return Err(RuntimeError(format!("Invalid SemVer '{trimmed}'")));
    }
    let prerelease = match pre_opt {
        Some("") => return Err(RuntimeError(format!("Empty prerelease in '{trimmed}'"))),
        Some(pre) => pre.split('.').map(ToOwned::to_owned).collect(),
        None => Vec::new(),
    };
    Ok(ParsedSemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}
