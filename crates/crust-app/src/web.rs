//! WebAssembly browser entry point mounting [`PaintApp`] via [`eframe::WebRunner`].

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::PaintApp;

/// Updates the browser tab `document.title` when running in a DOM context.
pub(crate) fn set_document_title(title: &str) {
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        document.set_title(title);
    }
}

#[wasm_bindgen(inline_js = r#"
export function reload_browser_page() {
    if (typeof window !== "undefined" && window.location) {
        window.location.reload();
    }
}
export async function fetch_same_origin_version_json() {
    const controller = typeof AbortController !== "undefined" ? new AbortController() : null;
    const timer = controller ? setTimeout(() => controller.abort(), 5000) : null;
    try {
        const resp = await fetch("/version.json", {
            cache: "no-store",
            credentials: "same-origin",
            mode: "same-origin",
            redirect: "error",
            signal: controller ? controller.signal : undefined,
        });
        if (!resp.ok) {
            return "";
        }
        return await resp.text();
    } catch (_) {
        return "";
    } finally {
        if (timer !== null) {
            clearTimeout(timer);
        }
    }
}
"#)]
extern "C" {
    fn reload_browser_page();
    async fn fetch_same_origin_version_json() -> wasm_bindgen::JsValue;
}

/// Reloads the current browser page on `wasm32`.
pub(crate) fn reload_page() {
    reload_browser_page();
}

/// Fetches same-origin `/version.json` (`connect-src 'self'`) without third-party requests.
pub(crate) fn spawn_web_version_check(
    ctx: eframe::egui::Context,
) -> std::sync::mpsc::Receiver<crate::updates::UpdateCheckState> {
    let (sender, receiver) = std::sync::mpsc::channel();
    wasm_bindgen_futures::spawn_local(async move {
        let raw = fetch_same_origin_version_json()
            .await
            .as_string()
            .unwrap_or_default();
        let outcome = if raw.trim().is_empty() {
            crate::updates::UpdateCheckState::WebManaged
        } else {
            crate::updates::parse_web_version_json(&raw)
                .unwrap_or(crate::updates::UpdateCheckState::WebManaged)
        };
        let _ = sender.send(outcome);
        ctx.request_repaint();
    });
    receiver
}

/// Mounts the Crust editor onto the HTML `<canvas>` identified by `canvas_id`.
///
/// # Errors
///
/// Returns a JavaScript error value when the DOM window, document, or canvas element
/// cannot be resolved, or if [`eframe::WebRunner`] fails to start WebGL/egui rendering.
#[wasm_bindgen]
#[expect(
    clippy::future_not_send,
    reason = "eframe::WebRunner runs on the single-threaded browser main thread and is !Send"
)]
pub async fn start_crust(canvas_id: &str) -> Result<(), wasm_bindgen::JsValue> {
    let window = web_sys::window()
        .ok_or_else(|| wasm_bindgen::JsValue::from_str("browser window is unavailable"))?;
    let document = window
        .document()
        .ok_or_else(|| wasm_bindgen::JsValue::from_str("browser document is unavailable"))?;
    let element = document
        .get_element_by_id(canvas_id)
        .ok_or_else(|| wasm_bindgen::JsValue::from_str("canvas element was not found"))?;
    let canvas: web_sys::HtmlCanvasElement = element.dyn_into().map_err(|_| {
        wasm_bindgen::JsValue::from_str("canvas_id element is not an HTML <canvas>")
    })?;
    set_document_title(&crate::default_window_title());

    eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(|cc| Ok(Box::new(PaintApp::new_with_ctx(&cc.egui_ctx)))),
        )
        .await
}
