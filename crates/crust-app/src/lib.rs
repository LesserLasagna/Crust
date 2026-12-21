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
