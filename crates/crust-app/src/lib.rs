//! Crust desktop application and headless GUI entry point.

mod analytics;
mod app;
pub mod flags;
mod logging;
mod state;
pub mod telemetry;

pub use app::PaintApp;
