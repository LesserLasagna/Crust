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
