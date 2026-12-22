//! Crust desktop and browser Paint application and headless GUI entry point.

#[cfg(not(target_arch = "wasm32"))]
mod analytics;
#[cfg(not(target_arch = "wasm32"))]
pub mod api;
mod app;
pub mod clipboard;
#[cfg(not(target_arch = "wasm32"))]
pub mod flags;
#[cfg(not(target_arch = "wasm32"))]
mod logging;
pub mod preferences;
mod state;
pub mod telemetry;
mod theme;
mod updates;
#[cfg(target_arch = "wasm32")]
pub mod web;
#[cfg(target_arch = "wasm32")]
mod web_clipboard;
#[cfg(target_arch = "wasm32")]
mod web_io;

pub use app::PaintApp;

/// Returns the default initial window and browser page title (`"Untitled - Crust v<version>"`).
#[must_use]
pub fn default_window_title() -> String {
    crust_core::version::format_window_title("Untitled", false)
}
