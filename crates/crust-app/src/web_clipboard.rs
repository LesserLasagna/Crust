//! Browser OS clipboard image bridge (`paste` events, `navigator.clipboard.read/write`) for `wasm32`.

use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::{Closure, wasm_bindgen};

use crate::clipboard::{MAX_CANVAS_RGBA_BYTES, MAX_CLIPBOARD_DIM, MAX_CLIPBOARD_PNG_BYTES};
use crate::state::WebClipboardIntent;

const RESULT_PASTE_BYTES: u8 = 0;
const RESULT_PASTE_EMPTY: u8 = 1;
const RESULT_COPY_OK: u8 = 3;
const RESULT_SKIPPED: u8 = 5;

#[wasm_bindgen(inline_js = r#"
const RESULT_PASTE_BYTES = 0;
const RESULT_PASTE_EMPTY = 1;
const RESULT_PASTE_ERROR = 2;
const RESULT_COPY_OK = 3;
const RESULT_COPY_ERROR = 4;
const RESULT_SKIPPED = 5;
const PASTE_DEDUP_WINDOW_MS = 500;

let maxDim = 16384;
let maxRgbaBytes = 64 * 1024 * 1024;
let maxPngBytes = 32 * 1024 * 1024;
let imagePasteEnabled = true;
let lastImagePasteMs = -1;
let pasteHandledSeq = 0;
let activePasteListener = null;
let activePasteCallback = null;

function nowMs() {
  return typeof performance !== "undefined" && typeof performance.now === "function"
    ? performance.now()
    : Date.now();
}

function errorMessage(err) {
  if (err && typeof err === "object") {
    const name = typeof err.name === "string" ? err.name : "";
    const msg = typeof err.message === "string" ? err.message : "";
    if (name && msg && !msg.includes(name)) return `${name}: ${msg}`;
    if (msg) return msg;
    if (name) return name;
  }
  return String(err || "Browser clipboard operation failed");
}

function emitPasteResult(result) {
  if (typeof activePasteCallback === "function") {
    activePasteCallback(result);
  }
}

async function blobToPngResult(blob, mimeType) {
  if (!blob) {
    return { kind: RESULT_PASTE_EMPTY };
  }
  if (mimeType === "image/png") {
    if (blob.size > maxPngBytes) {
      return { kind: RESULT_PASTE_ERROR, error: "clipboard image stream exceeds size limit" };
    }
    const buffer = await blob.arrayBuffer();
    if (buffer.byteLength > maxPngBytes) {
      return { kind: RESULT_PASTE_ERROR, error: "clipboard image stream exceeds size limit" };
    }
    return { kind: RESULT_PASTE_BYTES, bytes: new Uint8Array(buffer) };
  }

  if (typeof createImageBitmap !== "function" || typeof document === "undefined") {
    return { kind: RESULT_PASTE_ERROR, error: "browser cannot transcode clipboard image" };
  }
  const bitmap = await createImageBitmap(blob);
  try {
    const w = bitmap.width;
    const h = bitmap.height;
    if (
      !Number.isInteger(w) ||
      !Number.isInteger(h) ||
      w < 1 ||
      h < 1 ||
      w > maxDim ||
      h > maxDim
    ) {
      return {
        kind: RESULT_PASTE_ERROR,
        error: "clipboard PNG dimensions exceed supported bounds",
      };
    }
    if (w * h * 4 > maxRgbaBytes) {
      return { kind: RESULT_PASTE_ERROR, error: "clipboard image exceeds memory budget" };
    }
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext("2d");
    if (!ctx) {
      return { kind: RESULT_PASTE_ERROR, error: "canvas 2d context unavailable" };
    }
    ctx.drawImage(bitmap, 0, 0);
    const pngBlob = await new Promise((resolve, reject) => {
      canvas.toBlob((out) => {
        if (out) resolve(out);
        else reject(new Error("failed to encode clipboard image as PNG"));
      }, "image/png");
    });
    if (pngBlob.size > maxPngBytes) {
      return { kind: RESULT_PASTE_ERROR, error: "clipboard image stream exceeds size limit" };
    }
    const buffer = await pngBlob.arrayBuffer();
    if (buffer.byteLength > maxPngBytes) {
      return { kind: RESULT_PASTE_ERROR, error: "clipboard image stream exceeds size limit" };
    }
    return { kind: RESULT_PASTE_BYTES, bytes: new Uint8Array(buffer) };
  } finally {
    if (typeof bitmap.close === "function") {
      bitmap.close();
    }
  }
}

function findImageFromEventItems(items) {
  if (!items) return null;
  let fallback = null;
  for (let i = 0; i < items.length; i += 1) {
    const item = items[i];
    if (!item || item.kind !== "file" || typeof item.type !== "string") continue;
    if (item.type === "image/png") {
      const file = item.getAsFile();
      if (file) return { blob: file, mimeType: "image/png" };
    } else if (!fallback && item.type.startsWith("image/")) {
      const file = item.getAsFile();
      if (file) fallback = { blob: file, mimeType: item.type };
    }
  }
  return fallback;
}

export function set_image_paste_enabled(enabled) {
  imagePasteEnabled = Boolean(enabled);
}

export function install_paste_listener(callback, limitDim, limitRgba, limitPng) {
  if (typeof window === "undefined") return;
  uninstall_paste_listener();
  maxDim = limitDim;
  maxRgbaBytes = limitRgba;
  maxPngBytes = limitPng;
  activePasteCallback = callback;
  activePasteListener = (event) => {
    if (!imagePasteEnabled) return;
    const found = findImageFromEventItems(event.clipboardData && event.clipboardData.items);
    if (!found) return;
    event.preventDefault();
    event.stopPropagation();
    lastImagePasteMs = nowMs();
    pasteHandledSeq += 1;
    blobToPngResult(found.blob, found.mimeType)
      .then(emitPasteResult)
      .catch((err) => {
        emitPasteResult({ kind: RESULT_PASTE_ERROR, error: errorMessage(err) });
      });
  };
  window.addEventListener("paste", activePasteListener, true);
}

export function uninstall_paste_listener() {
  if (typeof window !== "undefined" && activePasteListener) {
    window.removeEventListener("paste", activePasteListener, true);
  }
  activePasteListener = null;
  activePasteCallback = null;
}

export async function read_clipboard_image() {
  if (lastImagePasteMs >= 0 && nowMs() - lastImagePasteMs < PASTE_DEDUP_WINDOW_MS) {
    return { kind: RESULT_SKIPPED };
  }
  const seqBefore = pasteHandledSeq;
  if (
    typeof navigator === "undefined" ||
    !navigator.clipboard ||
    typeof navigator.clipboard.read !== "function"
  ) {
    return { kind: RESULT_PASTE_EMPTY };
  }
  try {
    const items = await navigator.clipboard.read();
    if (pasteHandledSeq !== seqBefore) {
      return { kind: RESULT_SKIPPED };
    }
    let chosenItem = null;
    let chosenType = "";
    for (let i = 0; i < items.length; i += 1) {
      const item = items[i];
      const types = item && Array.isArray(item.types) ? item.types : [];
      if (types.includes("image/png")) {
        chosenItem = item;
        chosenType = "image/png";
        break;
      }
      if (!chosenItem) {
        const imgType = types.find((t) => typeof t === "string" && t.startsWith("image/"));
        if (imgType) {
          chosenItem = item;
          chosenType = imgType;
        }
      }
    }
    if (!chosenItem || !chosenType) {
      return { kind: RESULT_PASTE_EMPTY };
    }
    const blob = await chosenItem.getType(chosenType);
    if (pasteHandledSeq !== seqBefore) {
      return { kind: RESULT_SKIPPED };
    }
    return await blobToPngResult(blob, chosenType);
  } catch (err) {
    if (pasteHandledSeq !== seqBefore) {
      return { kind: RESULT_SKIPPED };
    }
    return { kind: RESULT_PASTE_ERROR, error: errorMessage(err) };
  }
}

export async function write_clipboard_png(bytes) {
  if (
    typeof navigator === "undefined" ||
    !navigator.clipboard ||
    typeof navigator.clipboard.write !== "function" ||
    typeof ClipboardItem === "undefined"
  ) {
    return { kind: RESULT_COPY_ERROR, error: "Clipboard image write API is unavailable" };
  }
  try {
    const payload = new Uint8Array(bytes);
    const blob = new Blob([payload], { type: "image/png" });
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
    return { kind: RESULT_COPY_OK };
  } catch (err) {
    return { kind: RESULT_COPY_ERROR, error: errorMessage(err) };
  }
}

export function clipboard_result_kind(res) {
  return res && typeof res.kind === "number" ? res.kind : RESULT_PASTE_ERROR;
}

export function clipboard_result_error(res) {
  return res && typeof res.error === "string"
    ? res.error
    : "Browser clipboard operation failed";
}

export function clipboard_result_bytes(res) {
  return res && res.bytes instanceof Uint8Array ? res.bytes : new Uint8Array(0);
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = "set_image_paste_enabled")]
    fn js_set_image_paste_enabled(enabled: bool);
    #[wasm_bindgen(js_name = "install_paste_listener")]
    fn js_install_paste_listener(
        callback: &JsValue,
        limit_dim: u32,
        limit_rgba: usize,
        limit_png: usize,
    );
    #[wasm_bindgen(js_name = "uninstall_paste_listener")]
    fn js_uninstall_paste_listener();
    #[wasm_bindgen(catch, js_name = "read_clipboard_image")]
    async fn js_read_clipboard_image() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = "write_clipboard_png")]
    async fn js_write_clipboard_png(bytes: &[u8]) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = "clipboard_result_kind")]
    fn js_clipboard_result_kind(res: &JsValue) -> u8;
    #[wasm_bindgen(js_name = "clipboard_result_error")]
    fn js_clipboard_result_error(res: &JsValue) -> String;
    #[wasm_bindgen(js_name = "clipboard_result_bytes")]
    fn js_clipboard_result_bytes(res: &JsValue) -> Vec<u8>;
}

/// Completed asynchronous browser clipboard event delivered back to [`PaintApp`](crate::PaintApp).
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum WebClipboardEvent {
    /// Decoded or raw bounded PNG bytes from a `paste` event or `navigator.clipboard.read()`.
    PasteBytes(Vec<u8>),
    /// No image item was present on the clipboard (or read API is unavailable).
    PasteEmpty,
    /// Clipboard image read or client-side transcode failed.
    PasteError(String),
    /// Asynchronous `navigator.clipboard.write()` succeeded.
    CopyOk,
    /// Asynchronous `navigator.clipboard.write()` failed or was denied.
    CopyError(String),
}

/// Non-blocking bridge wiring browser `paste` events and async clipboard APIs for `wasm32`.
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) struct WebClipboardBridge {
    tx: Sender<WebClipboardEvent>,
    rx: Receiver<WebClipboardEvent>,
    listener_callback: Option<Closure<dyn FnMut(JsValue)>>,
    last_paste_enabled: Option<bool>,
}

impl Default for WebClipboardBridge {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            listener_callback: None,
            last_paste_enabled: None,
        }
    }
}

impl Drop for WebClipboardBridge {
    fn drop(&mut self) {
        if self.listener_callback.is_some() {
            js_uninstall_paste_listener();
        }
    }
}

impl WebClipboardBridge {
    /// Ensures the `window` `paste` listener is installed and synchronizes whether browser
    /// image paste interception is currently enabled.
    pub(crate) fn sync(&mut self, ctx: &egui::Context, image_paste_enabled: bool) {
        if self.listener_callback.is_none() {
            let tx = self.tx.clone();
            let wake_ctx = ctx.clone();
            let callback = Closure::<dyn FnMut(JsValue)>::new(move |val: JsValue| {
                if let Some(event) = paste_result_to_event(&val) {
                    let _ = tx.send(event);
                    wake_ctx.request_repaint();
                }
            });
            js_install_paste_listener(
                callback.as_ref(),
                MAX_CLIPBOARD_DIM,
                MAX_CANVAS_RGBA_BYTES,
                MAX_CLIPBOARD_PNG_BYTES,
            );
            self.listener_callback = Some(callback);
        }
        if self.last_paste_enabled != Some(image_paste_enabled) {
            self.last_paste_enabled = Some(image_paste_enabled);
            js_set_image_paste_enabled(image_paste_enabled);
        }
    }

    /// Drains all completed browser clipboard events queued since the previous frame.
    pub(crate) fn drain_events(&self) -> Vec<WebClipboardEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }

    /// Dispatches a queued [`WebClipboardIntent`] using non-blocking browser APIs.
    pub(crate) fn dispatch(&self, intent: WebClipboardIntent, ctx: &egui::Context) {
        match intent {
            WebClipboardIntent::ReadImage => {
                let tx = self.tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let event = match js_read_clipboard_image().await {
                        Ok(val) => paste_result_to_event(&val),
                        Err(err) => Some(WebClipboardEvent::PasteError(format_js_error(&err))),
                    };
                    if let Some(ev) = event {
                        let _ = tx.send(ev);
                        ctx.request_repaint();
                    }
                });
            }
            WebClipboardIntent::WritePng(bytes) => {
                let tx = self.tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let event = match js_write_clipboard_png(&bytes).await {
                        Ok(val) => match js_clipboard_result_kind(&val) {
                            RESULT_COPY_OK => WebClipboardEvent::CopyOk,
                            _ => WebClipboardEvent::CopyError(js_clipboard_result_error(&val)),
                        },
                        Err(err) => WebClipboardEvent::CopyError(format_js_error(&err)),
                    };
                    let _ = tx.send(event);
                    ctx.request_repaint();
                });
            }
        }
    }
}

fn paste_result_to_event(val: &JsValue) -> Option<WebClipboardEvent> {
    match js_clipboard_result_kind(val) {
        RESULT_PASTE_BYTES => Some(WebClipboardEvent::PasteBytes(js_clipboard_result_bytes(
            val,
        ))),
        RESULT_PASTE_EMPTY => Some(WebClipboardEvent::PasteEmpty),
        RESULT_SKIPPED => None,
        _ => Some(WebClipboardEvent::PasteError(js_clipboard_result_error(
            val,
        ))),
    }
}

fn format_js_error(err: &JsValue) -> String {
    err.as_string()
        .unwrap_or_else(|| "Browser clipboard operation failed".to_owned())
}
