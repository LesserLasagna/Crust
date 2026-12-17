//! Crust desktop application and headless GUI entry point.

mod analytics;
mod app;
pub mod clipboard;
pub mod flags;
mod logging;
mod state;
pub mod telemetry;
mod theme;

pub use app::PaintApp;
