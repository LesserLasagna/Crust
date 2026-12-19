//! Browser OS clipboard image bridge (`paste` events, `navigator.clipboard.read/write`) for `wasm32`.

use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::{Closure, wasm_bindgen};

use crate::clipboard::{MAX_CANVAS_RGBA_BYTES, MAX_CLIPBOARD_DIM, MAX_CLIPBOARD_PNG_BYTES};
use crate::state::WebClipboardIntent;

#[wasm_bindgen(inline_js = r#"
let maxDim = 0;
let maxRgbaBytes = 0;
let maxPngBytes = 0;
let imagePasteEnabled = true;
let currentDocGen = 0;
let pasteEventSeq = 0;
let shortcutPastePending = false;
let shortcutPasteHandledByEvent = false;
let activePasteListener = null;
let activeKeydownListener = null;
let activePointerdownListener = null;
let activePasteCallback = null;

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

function readU16Le(bytes, offset) {
  return bytes[offset] | (bytes[offset + 1] << 8);
}

function readU16Be(bytes, offset) {
  return (bytes[offset] << 8) | bytes[offset + 1];
}

function readU24Le(bytes, offset) {
  return bytes[offset] | (bytes[offset + 1] << 8) | (bytes[offset + 2] << 16);
}

function readU32Le(bytes, offset) {
  return (
    (bytes[offset] |
      (bytes[offset + 1] << 8) |
      (bytes[offset + 2] << 16) |
      (bytes[offset + 3] << 24)) >>>
    0
  );
}

function readI32Le(bytes, offset) {
  return (
    bytes[offset] |
    (bytes[offset + 1] << 8) |
    (bytes[offset + 2] << 16) |
    (bytes[offset + 3] << 24)
  );
}

function asciiAt(bytes, offset, len) {
  let out = "";
  for (let i = 0; i < len; i += 1) {
    out += String.fromCharCode(bytes[offset + i]);
  }
  return out;
}

function preflightGif(bytes) {
  if (bytes.length < 10) return null;
  const sig = asciiAt(bytes, 0, 6);
  if (sig !== "GIF87a" && sig !== "GIF89a") return null;
  return { w: readU16Le(bytes, 6), h: readU16Le(bytes, 8) };
}

function preflightBmp(bytes) {
  if (bytes.length < 22 || bytes[0] !== 0x42 || bytes[1] !== 0x4d) return null;
  const dibSize = readU32Le(bytes, 14);
  if (dibSize === 12) {
    return { w: readU16Le(bytes, 18), h: readU16Le(bytes, 20) };
  }
  if (dibSize >= 40 && bytes.length >= 26) {
    const w = readI32Le(bytes, 18);
    const h = Math.abs(readI32Le(bytes, 22));
    return { w, h };
  }
  return null;
}

function preflightWebp(bytes) {
  if (bytes.length < 25) return null;
  if (asciiAt(bytes, 0, 4) !== "RIFF" || asciiAt(bytes, 8, 4) !== "WEBP") return null;
  const chunk = asciiAt(bytes, 12, 4);
  if (chunk === "VP8X") {
    if (bytes.length < 30) return null;
    return { w: readU24Le(bytes, 24) + 1, h: readU24Le(bytes, 27) + 1 };
  }
  if (chunk === "VP8 ") {
    if (bytes.length < 30) return null;
    if (bytes[23] !== 0x9d || bytes[24] !== 0x01 || bytes[25] !== 0x2a) return null;
    return { w: readU16Le(bytes, 26) & 0x3fff, h: readU16Le(bytes, 28) & 0x3fff };
  }
  if (chunk === "VP8L") {
    if (bytes.length < 25 || bytes[20] !== 0x2f) return null;
    const bits = readU32Le(bytes, 21);
    return { w: (bits & 0x3fff) + 1, h: ((bits >>> 14) & 0x3fff) + 1 };
  }
  return null;
}

function isJpegSofMarker(marker) {
  return (
    marker >= 0xc0 &&
    marker <= 0xcf &&
    marker !== 0xc4 &&
    marker !== 0xc8 &&
    marker !== 0xcc
  );
}

function preflightJpeg(bytes) {
  if (bytes.length < 4 || bytes[0] !== 0xff || bytes[1] !== 0xd8) return null;
  let pos = 2;
  while (pos < bytes.length) {
    if (bytes[pos] !== 0xff) return null;
    while (pos < bytes.length && bytes[pos] === 0xff) pos += 1;
    if (pos >= bytes.length) return null;
    const marker = bytes[pos];
    pos += 1;
    if (marker === 0x00 || marker === 0x01 || (marker >= 0xd0 && marker <= 0xd8)) {
      continue;
    }
    if (marker === 0xd9 || marker === 0xda) {
      return null;
    }
    if (pos + 2 > bytes.length) return null;
    const segLen = readU16Be(bytes, pos);
    if (segLen < 2 || pos + segLen > bytes.length) return null;
    if (isJpegSofMarker(marker)) {
      if (segLen < 7) return null;
      return { h: readU16Be(bytes, pos + 3), w: readU16Be(bytes, pos + 5) };
    }
    pos += segLen;
  }
  return null;
}

function preflightImageDimensions(bytes, mimeType) {
  const mime = typeof mimeType === "string" ? mimeType.toLowerCase() : "";
  if (mime === "image/jpeg" || mime === "image/jpg") return preflightJpeg(bytes);
  if (mime === "image/webp") return preflightWebp(bytes);
  if (mime === "image/gif") return preflightGif(bytes);
  if (mime === "image/bmp" || mime === "image/x-ms-bmp") return preflightBmp(bytes);
  return preflightJpeg(bytes) || preflightWebp(bytes) || preflightGif(bytes) || preflightBmp(bytes);
}

function validateDimensions(w, h) {
  if (
    !Number.isInteger(w) ||
    !Number.isInteger(h) ||
    w < 1 ||
    h < 1 ||
    w > maxDim ||
    h > maxDim
  ) {
    return "clipboard PNG dimensions exceed supported bounds";
  }
  if (w * h * 4 > maxRgbaBytes) {
    return "clipboard image exceeds memory budget";
  }
  return null;
}

async function blobToPngResult(blob, mimeType) {
  if (!blob) {
    return { kind: "empty" };
  }
  if (maxDim < 1 || maxRgbaBytes < 4 || maxPngBytes < 1) {
    return { kind: "unavailable", error: "clipboard limits are not initialized" };
  }
  if (blob.size > maxPngBytes) {
    return { kind: "rejected", error: "clipboard image stream exceeds size limit" };
  }
  const srcBuffer = await blob.arrayBuffer();
  if (srcBuffer.byteLength > maxPngBytes) {
    return { kind: "rejected", error: "clipboard image stream exceeds size limit" };
  }
  if (mimeType === "image/png") {
    return { kind: "ok", bytes: new Uint8Array(srcBuffer) };
  }

  const headerDims = preflightImageDimensions(new Uint8Array(srcBuffer), mimeType);
  if (!headerDims) {
    return { kind: "rejected", error: "unsupported clipboard image format" };
  }
  const headerErr = validateDimensions(headerDims.w, headerDims.h);
  if (headerErr) {
    return { kind: "rejected", error: headerErr };
  }
  if (typeof createImageBitmap !== "function" || typeof document === "undefined") {
    return { kind: "rejected", error: "browser cannot transcode clipboard image" };
  }
  let bitmap;
  try {
    bitmap = await createImageBitmap(new Blob([srcBuffer], { type: mimeType }));
  } catch (err) {
    return { kind: "rejected", error: errorMessage(err) };
  }
  try {
    const dimErr = validateDimensions(bitmap.width, bitmap.height);
    if (dimErr) {
      return { kind: "rejected", error: dimErr };
    }
    const canvas = document.createElement("canvas");
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const ctx = canvas.getContext("2d");
    if (!ctx) {
      return { kind: "rejected", error: "canvas 2d context unavailable" };
    }
    ctx.drawImage(bitmap, 0, 0);
    let pngBlob;
    try {
      pngBlob = await new Promise((resolve, reject) => {
        canvas.toBlob((out) => {
          if (out) resolve(out);
          else reject(new Error("failed to encode clipboard image as PNG"));
        }, "image/png");
      });
    } catch (err) {
      return { kind: "rejected", error: errorMessage(err) };
    }
    if (pngBlob.size > maxPngBytes) {
      return { kind: "rejected", error: "clipboard image stream exceeds size limit" };
    }
    const outBuffer = await pngBlob.arrayBuffer();
    if (outBuffer.byteLength > maxPngBytes) {
      return { kind: "rejected", error: "clipboard image stream exceeds size limit" };
    }
    return { kind: "ok", bytes: new Uint8Array(outBuffer) };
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

export function set_paste_context(enabled, docGen) {
  imagePasteEnabled = Boolean(enabled);
  currentDocGen = docGen;
}

export function install_paste_listener(callback, limitDim, limitRgba, limitPng) {
  if (typeof window === "undefined") return;
  uninstall_paste_listener();
  maxDim = limitDim;
  maxRgbaBytes = limitRgba;
  maxPngBytes = limitPng;
  activePasteCallback = callback;

  activeKeydownListener = (event) => {
    if (
      (event.ctrlKey || event.metaKey) &&
      typeof event.key === "string" &&
      event.key.toLowerCase() === "v"
    ) {
      shortcutPastePending = true;
      shortcutPasteHandledByEvent = false;
    }
  };
  activePointerdownListener = () => {
    shortcutPastePending = false;
    shortcutPasteHandledByEvent = false;
  };
  activePasteListener = (event) => {
    if (!imagePasteEnabled) return;
    const found = findImageFromEventItems(event.clipboardData && event.clipboardData.items);
    if (!found) {
      shortcutPastePending = false;
      shortcutPasteHandledByEvent = false;
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    pasteEventSeq += 1;
    if (shortcutPastePending) {
      shortcutPasteHandledByEvent = true;
      shortcutPastePending = false;
    }
    const eventDocGen = currentDocGen;
    blobToPngResult(found.blob, found.mimeType)
      .then((res) => emitPasteResult({ ...res, has_seq: false, seq: 0, doc_gen: eventDocGen }))
      .catch((err) => {
        emitPasteResult({
          kind: "rejected",
          error: errorMessage(err),
          has_seq: false,
          seq: 0,
          doc_gen: eventDocGen,
        });
      });
  };
  window.addEventListener("keydown", activeKeydownListener, true);
  window.addEventListener("pointerdown", activePointerdownListener, true);
  window.addEventListener("paste", activePasteListener, true);
}

export function uninstall_paste_listener() {
  if (typeof window !== "undefined") {
    if (activeKeydownListener) {
      window.removeEventListener("keydown", activeKeydownListener, true);
    }
    if (activePointerdownListener) {
      window.removeEventListener("pointerdown", activePointerdownListener, true);
    }
    if (activePasteListener) {
      window.removeEventListener("paste", activePasteListener, true);
    }
  }
  activeKeydownListener = null;
  activePointerdownListener = null;
  activePasteListener = null;
  activePasteCallback = null;
}

export async function read_clipboard_image(seq, docGen) {
  if (shortcutPasteHandledByEvent) {
    shortcutPasteHandledByEvent = false;
    return { kind: "skipped", has_seq: true, seq, doc_gen: docGen };
  }
  shortcutPastePending = false;
  const seqBefore = pasteEventSeq;
  if (
    typeof navigator === "undefined" ||
    !navigator.clipboard ||
    typeof navigator.clipboard.read !== "function"
  ) {
    return { kind: "empty", has_seq: true, seq, doc_gen: docGen };
  }
  try {
    const items = await navigator.clipboard.read();
    if (pasteEventSeq !== seqBefore) {
      return { kind: "skipped", has_seq: true, seq, doc_gen: docGen };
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
      return { kind: "empty", has_seq: true, seq, doc_gen: docGen };
    }
    const blob = await chosenItem.getType(chosenType);
    if (pasteEventSeq !== seqBefore) {
      return { kind: "skipped", has_seq: true, seq, doc_gen: docGen };
    }
    const result = await blobToPngResult(blob, chosenType);
    if (pasteEventSeq !== seqBefore) {
      return { kind: "skipped", has_seq: true, seq, doc_gen: docGen };
    }
    return { ...result, has_seq: true, seq, doc_gen: docGen };
  } catch (err) {
    if (pasteEventSeq !== seqBefore) {
      return { kind: "skipped", has_seq: true, seq, doc_gen: docGen };
    }
    return { kind: "unavailable", error: errorMessage(err), has_seq: true, seq, doc_gen: docGen };
  }
}

export async function write_clipboard_png(seq, bytes) {
  if (
    typeof navigator === "undefined" ||
    !navigator.clipboard ||
    typeof navigator.clipboard.write !== "function" ||
    typeof ClipboardItem === "undefined"
  ) {
    return { kind: "unavailable", error: "Clipboard image write API is unavailable", seq };
  }
  try {
    const payload = new Uint8Array(bytes);
    const blob = new Blob([payload], { type: "image/png" });
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
    return { kind: "ok", seq };
  } catch (err) {
    return { kind: "unavailable", error: errorMessage(err), seq };
  }
}

export function clipboard_result_kind(res) {
  return res && typeof res.kind === "string" ? res.kind : "unavailable";
}

export function clipboard_result_error(res) {
  return res && typeof res.error === "string"
    ? res.error
    : "Browser clipboard operation failed";
}

export function clipboard_result_bytes(res) {
  return res && res.bytes instanceof Uint8Array ? res.bytes : new Uint8Array(0);
}

export function clipboard_result_has_seq(res) {
  return Boolean(res && res.has_seq);
}

export function clipboard_result_seq(res) {
  return res && typeof res.seq === "number" ? res.seq : 0;
}

export function clipboard_result_doc_gen(res) {
  return res && typeof res.doc_gen === "number" ? res.doc_gen : 0;
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = "set_paste_context")]
    fn js_set_paste_context(enabled: bool, doc_gen: f64);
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
    async fn js_read_clipboard_image(seq: f64, doc_gen: f64) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = "write_clipboard_png")]
    async fn js_write_clipboard_png(seq: f64, bytes: &[u8]) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = "clipboard_result_kind")]
    fn js_clipboard_result_kind(res: &JsValue) -> String;
    #[wasm_bindgen(js_name = "clipboard_result_error")]
    fn js_clipboard_result_error(res: &JsValue) -> String;
    #[wasm_bindgen(js_name = "clipboard_result_bytes")]
    fn js_clipboard_result_bytes(res: &JsValue) -> Vec<u8>;
    #[wasm_bindgen(js_name = "clipboard_result_has_seq")]
    fn js_clipboard_result_has_seq(res: &JsValue) -> bool;
    #[wasm_bindgen(js_name = "clipboard_result_seq")]
    fn js_clipboard_result_seq(res: &JsValue) -> f64;
    #[wasm_bindgen(js_name = "clipboard_result_doc_gen")]
    fn js_clipboard_result_doc_gen(res: &JsValue) -> f64;
}

/// Completed asynchronous browser clipboard event delivered back to [`PaintApp`](crate::PaintApp).
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "binary crate enforces rustc unreachable_pub"
)]
pub(crate) enum WebClipboardEvent {
    /// Decoded or raw bounded PNG bytes from a `paste` event or `navigator.clipboard.read()`.
    PasteBytes {
        /// Request sequence for `ReadImage`, or `None` for a direct browser `paste` event.
        seq: Option<u64>,
        /// Document generation active when this paste began.
        doc_gen: u64,
        /// Bounded PNG bytes.
        bytes: Vec<u8>,
    },
    /// No image item was present on the clipboard (or read API is unavailable).
    PasteEmpty {
        /// Request sequence for `ReadImage`, or `None` for a direct browser `paste` event.
        seq: Option<u64>,
        /// Document generation active when this paste began.
        doc_gen: u64,
    },
    /// Clipboard image payload was rejected (oversized, unsupported, or corrupt decode).
    PasteRejected {
        /// Request sequence for `ReadImage`, or `None` for a direct browser `paste` event.
        seq: Option<u64>,
        /// Document generation active when this paste began.
        doc_gen: u64,
        /// Human-readable rejection reason.
        msg: String,
    },
    /// Clipboard image read API was unavailable or denied permission.
    PasteUnavailable {
        /// Request sequence for `ReadImage`, or `None` for a direct browser `paste` event.
        seq: Option<u64>,
        /// Document generation active when this paste began.
        doc_gen: u64,
        /// Human-readable backend error.
        msg: String,
    },
    /// Asynchronous `navigator.clipboard.write()` succeeded.
    CopyOk {
        /// Sequence number assigned when the write was queued.
        seq: u64,
    },
    /// Asynchronous `navigator.clipboard.write()` failed or was denied.
    CopyError {
        /// Sequence number assigned when the write was queued.
        seq: u64,
        /// Human-readable backend error.
        msg: String,
    },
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
    last_context: Option<(bool, u64)>,
}

impl Default for WebClipboardBridge {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            listener_callback: None,
            last_context: None,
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
    /// Ensures the `window` `paste` listener is installed and synchronizes paste enablement and
    /// active document generation.
    pub(crate) fn sync(&mut self, ctx: &egui::Context, image_paste_enabled: bool, doc_gen: u64) {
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
        let next = (image_paste_enabled, doc_gen);
        if self.last_context != Some(next) {
            self.last_context = Some(next);
            js_set_paste_context(image_paste_enabled, u64_to_f64(doc_gen));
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
            WebClipboardIntent::ReadImage { seq, doc_gen } => {
                let tx = self.tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let event =
                        match js_read_clipboard_image(u64_to_f64(seq), u64_to_f64(doc_gen)).await {
                            Ok(val) => paste_result_to_event(&val),
                            Err(err) => Some(WebClipboardEvent::PasteUnavailable {
                                seq: Some(seq),
                                doc_gen,
                                msg: format_js_error(&err),
                            }),
                        };
                    if let Some(ev) = event {
                        let _ = tx.send(ev);
                        ctx.request_repaint();
                    }
                });
            }
            WebClipboardIntent::WritePng { seq, bytes } => {
                let tx = self.tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let event = match js_write_clipboard_png(u64_to_f64(seq), &bytes).await {
                        Ok(val) => match js_clipboard_result_kind(&val).as_str() {
                            "ok" => WebClipboardEvent::CopyOk { seq },
                            _ => WebClipboardEvent::CopyError {
                                seq,
                                msg: js_clipboard_result_error(&val),
                            },
                        },
                        Err(err) => WebClipboardEvent::CopyError {
                            seq,
                            msg: format_js_error(&err),
                        },
                    };
                    let _ = tx.send(event);
                    ctx.request_repaint();
                });
            }
        }
    }
}

fn paste_result_to_event(val: &JsValue) -> Option<WebClipboardEvent> {
    let seq = js_clipboard_result_has_seq(val).then(|| f64_to_u64(js_clipboard_result_seq(val)));
    let doc_gen = f64_to_u64(js_clipboard_result_doc_gen(val));
    match js_clipboard_result_kind(val).as_str() {
        "ok" => Some(WebClipboardEvent::PasteBytes {
            seq,
            doc_gen,
            bytes: js_clipboard_result_bytes(val),
        }),
        "empty" => Some(WebClipboardEvent::PasteEmpty { seq, doc_gen }),
        "rejected" => Some(WebClipboardEvent::PasteRejected {
            seq,
            doc_gen,
            msg: js_clipboard_result_error(val),
        }),
        "skipped" => None,
        _ => Some(WebClipboardEvent::PasteUnavailable {
            seq,
            doc_gen,
            msg: js_clipboard_result_error(val),
        }),
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "monotonic clipboard seq and doc_gen counters stay well below 2^53 in any browser session"
)]
const fn u64_to_f64(value: u64) -> f64 {
    value as f64
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "JS passes non-negative integer seq and doc_gen counters back from u64_to_f64"
)]
fn f64_to_u64(value: f64) -> u64 {
    if value.is_finite() && value >= 0.0 {
        value as u64
    } else {
        0
    }
}

fn format_js_error(err: &JsValue) -> String {
    err.as_string()
        .unwrap_or_else(|| "Browser clipboard operation failed".to_owned())
}
