//! Desktop GUI entry point for Crust.

use crust_app::PaintApp;
use eframe::egui;

fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Untitled - Crust")
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([640.0, 480.0]),
        // Let Crust route Ctrl/Cmd+C/X/V itself so canvas clipboard works even when
        // the OS clipboard is empty, while still forwarding text-field clipboard events.
        clipboard_shortcuts: false,
        ..Default::default()
    }
}

fn main() -> eframe::Result {
    crust_app::telemetry::initialize();
    let result = crust_app::telemetry::run(|| {
        eframe::run_native(
            "Crust",
            native_options(),
            Box::new(|cc| Ok(Box::new(PaintApp::new_with_ctx(&cc.egui_ctx)))),
        )
    });
    crust_app::telemetry::shutdown();
    result
}

#[cfg(test)]
mod tests {
    use super::native_options;

    #[test]
    fn native_options_sets_viewport_sizes() {
        let opts = native_options();
        assert_eq!(opts.viewport.title.as_deref(), Some("Untitled - Crust"));
        assert!(!opts.clipboard_shortcuts);
    }
}
