//! Browser File System Access, Blob download, file picker, and `beforeunload` bridge (`wasm32`).

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::state::WebFileIntent;

const RESULT_OK: u8 = 0;
const RESULT_CANCELLED: u8 = 1;

#[wasm_bindgen(inline_js = r#"
let activeSaveHandle = null;
let unsavedDirty = false;
let unloadListenerInstalled = false;

function ensureUnloadListener() {
  if (unloadListenerInstalled || typeof window === "undefined") return;
  unloadListenerInstalled = true;
  window.addEventListener("beforeunload", (event) => {
    if (!unsavedDirty) return;
    event.preventDefault();
    event.returnValue = "";
  });
}

export function set_unsaved_guard(dirty) {
  unsavedDirty = Boolean(dirty);
  ensureUnloadListener();
}

export function has_fs_access() {
  return (
    typeof window !== "undefined" &&
    typeof window.showSaveFilePicker === "function"
  );
}

export function has_retained_handle() {
  return activeSaveHandle !== null;
}

export function clear_retained_handle() {
  activeSaveHandle = null;
}

function isAbortError(err) {
  return Boolean(err && typeof err === "object" && err.name === "AbortError");
}

function errorMessage(err) {
  if (err && typeof err === "object" && typeof err.message === "string" && err.message) {
    return err.message;
  }
  return String(err || "Browser file operation failed");
}

function openWithInputElement(enforceMaxBytes) {
  return new Promise((resolve) => {
    if (typeof document === "undefined") {
      resolve({ kind: 2, error: "browser document is unavailable" });
      return;
    }
    const input = document.createElement("input");
    input.type = "file";
    input.accept = "image/png,.png";
    input.style.display = "none";
    let settled = false;

    const cleanup = () => {
      input.removeEventListener("change", onChange);
      input.removeEventListener("cancel", onCancel);
      if (input.parentNode) {
        input.parentNode.removeChild(input);
      }
    };

    const finish = (result) => {
      if (settled) return;
      settled = true;
      cleanup();
      resolve(result);
    };

    const onCancel = () => {
      finish({ kind: 1 });
    };

    const onChange = async () => {
      try {
        const file = input.files && input.files[0];
        if (!file) {
          finish({ kind: 1 });
          return;
        }
        finish(await readBoundedPngFile(file, enforceMaxBytes));
      } catch (err) {
        finish({ kind: 2, error: errorMessage(err) });
      }
    };

    input.addEventListener("change", onChange);
    input.addEventListener("cancel", onCancel);
    document.body.appendChild(input);
    input.click();
  });
}

const MAX_PNG_FILE_BYTES = 64 * 1024 * 1024;

async function readBoundedPngFile(file, enforceMaxBytes) {
  if (enforceMaxBytes && typeof file.size === "number" && file.size > MAX_PNG_FILE_BYTES) {
    return {
      kind: 2,
      error: `PNG file exceeds maximum supported size of ${MAX_PNG_FILE_BYTES} bytes`,
    };
  }
  const buffer = await file.arrayBuffer();
  return {
    kind: 0,
    name: file.name || "image.png",
    bytes: new Uint8Array(buffer),
  };
}

export async function pick_open_png(enforceMaxBytes) {
  if (
    typeof window !== "undefined" &&
    typeof window.showOpenFilePicker === "function"
  ) {
    try {
      const handles = await window.showOpenFilePicker({
        multiple: false,
        types: [
          {
            description: "PNG image",
            accept: { "image/png": [".png"] },
          },
        ],
      });
      const handle = handles && handles[0];
      if (!handle) {
        return { kind: 1 };
      }
      const file = await handle.getFile();
      return await readBoundedPngFile(file, enforceMaxBytes);
    } catch (err) {
      if (isAbortError(err)) {
        return { kind: 1 };
      }
      return { kind: 2, error: errorMessage(err) };
    }
  }
  return await openWithInputElement(enforceMaxBytes);
}

function normalizePngFilename(filename) {
  const trimmed = typeof filename === "string" ? filename.trim() : "";
  const base = trimmed || "untitled.png";
  return base.toLowerCase() === ".png"
    ? "untitled.png"
    : base.toLowerCase().endsWith(".png")
      ? base
      : `${base}.png`;
}

function isDownloadBlockedContext() {
  try {
    if (typeof document === "undefined" || !document.body) {
      return true;
    }
    if (
      typeof HTMLAnchorElement !== "undefined" &&
      !("download" in HTMLAnchorElement.prototype)
    ) {
      return true;
    }
    if (typeof window !== "undefined" && window.frameElement) {
      const sandbox = window.frameElement.getAttribute("sandbox");
      if (
        sandbox !== null &&
        !sandbox.toLowerCase().split(/\s+/).includes("allow-downloads")
      ) {
        return true;
      }
    }
  } catch (_) {
    // Cross-origin frameElement access throws SecurityError; do not assume
    // <a download> is blocked when only cross-origin embedding hides frameElement.
    return false;
  }
  return false;
}

function saveViaBlobFallback(suggestedName, payload) {
  if (isDownloadBlockedContext()) {
    return {
      kind: 2,
      error: "Browser blocked download fallback",
    };
  }
  const filename = normalizePngFilename(suggestedName);
  activeSaveHandle = null;
  const err = download_png_blob(filename, payload);
  if (err) {
    return { kind: 2, error: err };
  }
  return { kind: 0, name: filename };
}

export async function save_png_in_place(bytes) {
  const payload = new Uint8Array(bytes);
  if (!activeSaveHandle) {
    return saveViaBlobFallback("untitled.png", payload);
  }
  const fallbackName = normalizePngFilename(activeSaveHandle.name || "untitled.png");
  try {
    const writable = await activeSaveHandle.createWritable();
    await writable.write(payload);
    await writable.close();
    return {
      kind: 0,
      name: fallbackName,
    };
  } catch (err) {
    if (isAbortError(err)) {
      return { kind: 1 };
    }
    return saveViaBlobFallback(fallbackName, payload);
  }
}

export async function pick_save_png(suggestedName, bytes) {
  const payload = new Uint8Array(bytes);
  let chosenName = normalizePngFilename(suggestedName);
  if (
    typeof window === "undefined" ||
    typeof window.showSaveFilePicker !== "function"
  ) {
    return saveViaBlobFallback(chosenName, payload);
  }
  try {
    const handle = await window.showSaveFilePicker({
      suggestedName: chosenName,
      types: [
        {
          description: "PNG image",
          accept: { "image/png": [".png"] },
        },
      ],
    });
    chosenName = normalizePngFilename(handle.name || chosenName);
    const writable = await handle.createWritable();
    await writable.write(payload);
    await writable.close();
    activeSaveHandle = handle;
    return {
      kind: 0,
      name: chosenName,
    };
  } catch (err) {
    if (isAbortError(err)) {
      return { kind: 1 };
    }
    return saveViaBlobFallback(chosenName, payload);
  }
}

export function download_png_blob(filename, bytes) {
  try {
    if (isDownloadBlockedContext()) {
      return "Browser blocked download fallback";
    }
    const payload = new Uint8Array(bytes);
    const blob = new Blob([payload], { type: "image/png" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = normalizePngFilename(filename);
    link.style.display = "none";
    document.body.appendChild(link);
    link.click();
    if (link.parentNode) {
      link.parentNode.removeChild(link);
    }
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    return "";
  } catch (err) {
    return errorMessage(err);
  }
}

export function result_kind(res) {
  return res && typeof res.kind === "number" ? res.kind : 2;
}

export function result_name(res) {
  return res && typeof res.name === "string" ? res.name : "untitled.png";
}

export function result_error(res) {
  return res && typeof res.error === "string"
    ? res.error
    : "Browser file operation failed";
}

export function result_bytes(res) {
  return res && res.bytes instanceof Uint8Array ? res.bytes : new Uint8Array(0);
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = "has_fs_access")]
    fn js_has_fs_access() -> bool;
    #[wasm_bindgen(js_name = "has_retained_handle")]
    fn js_has_retained_handle() -> bool;
    #[wasm_bindgen(js_name = "clear_retained_handle")]
    fn js_clear_retained_handle();
    #[wasm_bindgen(js_name = "set_unsaved_guard")]
    fn js_set_unsaved_guard(dirty: bool);
    #[wasm_bindgen(catch, js_name = "pick_open_png")]
    async fn js_pick_open_png(enforce_max_bytes: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = "save_png_in_place")]
    async fn js_save_png_in_place(bytes: &[u8]) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = "pick_save_png")]
    async fn js_pick_save_png(suggested_name: &str, bytes: &[u8]) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = "download_png_blob")]
    fn js_download_png_blob(filename: &str, bytes: &[u8]) -> String;
    #[wasm_bindgen(js_name = "result_kind")]
    fn js_result_kind(res: &JsValue) -> u8;
    #[wasm_bindgen(js_name = "result_name")]
    fn js_result_name(res: &JsValue) -> String;
    #[wasm_bindgen(js_name = "result_error")]
    fn js_result_error(res: &JsValue) -> String;
    #[wasm_bindgen(js_name = "result_bytes")]
    fn js_result_bytes(res: &JsValue) -> Vec<u8>;
}

/// Reads a `Uint8Array` payload from a JS result object, returning empty bytes if absent.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) fn result_bytes(res: &JsValue) -> Vec<u8> {
    js_result_bytes(res)
}

/// Completed asynchronous browser file I/O event delivered back to [`PaintApp`](crate::PaintApp).
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum WebIoEvent {
    /// Browser picker returned a PNG file payload.
    Opened {
        /// Basename chosen by the user.
        name: String,
        /// Raw PNG bytes.
        bytes: Vec<u8>,
    },
    /// Browser picker returned a PNG file payload to place onto the active canvas.
    Placed {
        /// Document generation active when the picker was requested.
        doc_gen: u64,
        /// Monotonic placement request sequence.
        seq: u64,
        /// Raw PNG bytes.
        bytes: Vec<u8>,
    },
    /// Browser placement picker failed.
    PlaceFailed {
        /// Document generation active when the picker was requested.
        doc_gen: u64,
        /// Monotonic placement request sequence.
        seq: u64,
        /// Human-readable error message.
        message: String,
    },
    /// User cancelled a browser placement picker dialog.
    PlaceCancelled {
        /// Document generation active when the picker was requested.
        doc_gen: u64,
        /// Monotonic placement request sequence.
        seq: u64,
    },
    /// Dragged browser file finished reading asynchronously.
    DroppedOpened {
        /// Basename from dropped file handle.
        name: String,
        /// Raw PNG bytes.
        bytes: Vec<u8>,
    },
    /// Browser open operation failed.
    OpenFailed(String),
    /// Browser save or download succeeded.
    Saved {
        /// Monotonic save request sequence.
        seq: u64,
        /// Document generation active when the save was queued.
        doc_gen: u64,
        /// Hash of `(width, height, rgba)` at save dispatch time.
        snapshot_hash: u64,
        /// Basename written to handle or download.
        name: String,
    },
    /// Browser save or download failed.
    SaveFailed {
        /// Monotonic save request sequence.
        seq: u64,
        /// Document generation active when the save was queued.
        doc_gen: u64,
        /// Hash of `(width, height, rgba)` at save dispatch time.
        snapshot_hash: u64,
        /// Human-readable error message.
        message: String,
    },
    /// User cancelled a browser save picker dialog.
    SaveCancelled {
        /// Monotonic save request sequence.
        seq: u64,
    },
    /// User cancelled a browser open picker dialog.
    Cancelled,
}

/// Non-blocking bridge dispatching browser file intents and collecting completion events.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct WebIoBridge {
    tx: Sender<WebIoEvent>,
    rx: Receiver<WebIoEvent>,
    last_dirty_guard: Option<bool>,
}

impl Default for WebIoBridge {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            last_dirty_guard: None,
        }
    }
}

impl WebIoBridge {
    /// Returns whether the browser exposes the File System Access save picker.
    pub(crate) fn has_fs_access() -> bool {
        js_has_fs_access()
    }

    /// Returns whether a `FileSystemFileHandle` is currently retained from a prior Save As.
    pub(crate) fn has_retained_handle() -> bool {
        js_has_retained_handle()
    }

    /// Synchronizes the browser `beforeunload` confirmation listener when `dirty` changes.
    pub(crate) fn sync_dirty_guard(&mut self, dirty: bool) {
        if self.last_dirty_guard != Some(dirty) {
            self.last_dirty_guard = Some(dirty);
            js_set_unsaved_guard(dirty);
        }
    }

    /// Drains all completed browser file I/O events queued since the previous frame.
    pub(crate) fn drain_events(&self) -> Vec<WebIoEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }

    fn dispatch_open_picker<F>(&self, ctx: &egui::Context, enforce_max_bytes: bool, map_result: F)
    where
        F: FnOnce(Result<(String, Vec<u8>), Option<String>>) -> WebIoEvent + 'static,
    {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let outcome = match js_pick_open_png(enforce_max_bytes).await {
                Ok(res) => match js_result_kind(&res) {
                    RESULT_OK => Ok((js_result_name(&res), js_result_bytes(&res))),
                    RESULT_CANCELLED => Err(None),
                    _ => Err(Some(js_result_error(&res))),
                },
                Err(err) => Err(Some(format_js_error(&err))),
            };
            let _ = tx.send(map_result(outcome));
            ctx.request_repaint();
        });
    }

    fn dispatch_save_async<F>(
        &self,
        ctx: &egui::Context,
        seq: u64,
        doc_gen: u64,
        snapshot_hash: u64,
        fut: F,
    ) where
        F: std::future::Future<Output = Result<JsValue, JsValue>> + 'static,
    {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let event = save_result_to_event(seq, doc_gen, snapshot_hash, fut.await);
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    }

    /// Dispatches a queued [`WebFileIntent`] using non-blocking browser APIs.
    pub(crate) fn dispatch(&self, intent: WebFileIntent, ctx: &egui::Context) {
        match intent {
            WebFileIntent::OpenPicker => {
                self.dispatch_open_picker(ctx, false, |outcome| match outcome {
                    Ok((name, bytes)) => WebIoEvent::Opened { name, bytes },
                    Err(None) => WebIoEvent::Cancelled,
                    Err(Some(msg)) => WebIoEvent::OpenFailed(msg),
                });
            }
            WebFileIntent::PlacePicker { doc_gen, seq } => {
                self.dispatch_open_picker(ctx, true, move |outcome| match outcome {
                    Ok((_, bytes)) => WebIoEvent::Placed {
                        doc_gen,
                        seq,
                        bytes,
                    },
                    Err(None) => WebIoEvent::PlaceCancelled { doc_gen, seq },
                    Err(Some(message)) => WebIoEvent::PlaceFailed {
                        doc_gen,
                        seq,
                        message,
                    },
                });
            }
            WebFileIntent::SaveInPlace {
                seq,
                doc_gen,
                snapshot_hash,
                bytes,
            } => {
                self.dispatch_save_async(ctx, seq, doc_gen, snapshot_hash, async move {
                    js_save_png_in_place(&bytes).await
                });
            }
            WebFileIntent::SaveAsPicker {
                seq,
                doc_gen,
                snapshot_hash,
                suggested_name,
                bytes,
            } => {
                self.dispatch_save_async(ctx, seq, doc_gen, snapshot_hash, async move {
                    js_pick_save_png(&suggested_name, &bytes).await
                });
            }
            WebFileIntent::Download {
                seq,
                doc_gen,
                snapshot_hash,
                filename,
                bytes,
            } => {
                let err = js_download_png_blob(&filename, &bytes);
                let event = if err.is_empty() {
                    WebIoEvent::Saved {
                        seq,
                        doc_gen,
                        snapshot_hash,
                        name: filename,
                    }
                } else {
                    WebIoEvent::SaveFailed {
                        seq,
                        doc_gen,
                        snapshot_hash,
                        message: err,
                    }
                };
                let _ = self.tx.send(event);
                ctx.request_repaint();
            }
            WebFileIntent::ClearRetainedHandle => {
                js_clear_retained_handle();
            }
        }
    }

    /// Reads an asynchronously dropped browser file handle and queues a dropped-open event.
    pub(crate) fn open_dropped(
        &self,
        file: Arc<dyn egui::DroppedFile + Send + Sync>,
        ctx: &egui::Context,
    ) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let name = file.path().display().to_string();
            let event = match file.bytes_async().await {
                Ok(bytes) => WebIoEvent::DroppedOpened { name, bytes },
                Err(err) => WebIoEvent::OpenFailed(err),
            };
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    }
}

fn save_result_to_event(
    seq: u64,
    doc_gen: u64,
    snapshot_hash: u64,
    res: Result<JsValue, JsValue>,
) -> WebIoEvent {
    match res {
        Ok(val) => match js_result_kind(&val) {
            RESULT_OK => WebIoEvent::Saved {
                seq,
                doc_gen,
                snapshot_hash,
                name: js_result_name(&val),
            },
            RESULT_CANCELLED => WebIoEvent::SaveCancelled { seq },
            _ => WebIoEvent::SaveFailed {
                seq,
                doc_gen,
                snapshot_hash,
                message: js_result_error(&val),
            },
        },
        Err(err) => WebIoEvent::SaveFailed {
            seq,
            doc_gen,
            snapshot_hash,
            message: format_js_error(&err),
        },
    }
}

fn format_js_error(err: &JsValue) -> String {
    err.as_string()
        .unwrap_or_else(|| "Browser file operation failed".to_owned())
}
