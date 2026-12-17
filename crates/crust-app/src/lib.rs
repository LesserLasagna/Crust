//! Crust desktop and browser Paint application and headless GUI entry point.

#[cfg(not(target_arch = "wasm32"))]
mod analytics;
mod app;
pub mod clipboard;
#[cfg(not(target_arch = "wasm32"))]
pub mod flags;
#[cfg(not(target_arch = "wasm32"))]
mod logging;
mod state;
pub mod telemetry;
mod theme;
#[cfg(target_arch = "wasm32")]
pub mod web;

pub use app::PaintApp;
