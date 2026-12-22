//! Desktop GUI entry point for Crust.

#[cfg(not(target_arch = "wasm32"))]
use crust_app::PaintApp;
#[cfg(not(target_arch = "wasm32"))]
use eframe::egui;

#[cfg(not(target_arch = "wasm32"))]
fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(crust_app::default_window_title())
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([640.0, 480.0]),
        // Let Crust route Ctrl/Cmd+C/X/V itself so canvas clipboard works even when
        // the OS clipboard is empty, while still forwarding text-field clipboard events.
        clipboard_shortcuts: false,
        ..Default::default()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_version_flag(args: &[std::ffi::OsString]) -> bool {
    matches!(args, [flag] if flag == "-V" || flag == "--version")
}

#[cfg(not(target_arch = "wasm32"))]
fn run() -> eframe::Result {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if parse_version_flag(&args) {
        use std::io::Write;
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "crust {}", crust_core::version::release_version());
        return Ok(());
    }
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

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    run()
}

#[cfg(all(target_arch = "wasm32", not(test)))]
fn main() {}

#[cfg(test)]
mod tests {
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_options_sets_viewport_sizes() {
        let opts = super::native_options();
        let expected = format!(
            "Untitled - Crust v{}",
            crust_core::version::release_version()
        );
        assert_eq!(opts.viewport.title.as_deref(), Some(expected.as_str()));
        assert!(!opts.clipboard_shortcuts);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn parse_version_flag_matches_short_and_long_flags_only() {
        use std::ffi::OsString;
        assert!(super::parse_version_flag(&[OsString::from("-V")]));
        assert!(super::parse_version_flag(&[OsString::from("--version")]));
        assert!(!super::parse_version_flag(&[]));
        assert!(!super::parse_version_flag(&[OsString::from("drawing.png")]));
        assert!(!super::parse_version_flag(&[
            OsString::from("--version"),
            OsString::from("extra"),
        ]));
    }

    #[cfg(all(not(target_arch = "wasm32"), unix))]
    #[test]
    fn parse_version_flag_ignores_non_utf8_os_args() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        assert!(!super::parse_version_flag(&[OsString::from_vec(vec![
            0xff
        ])]));
    }
}
