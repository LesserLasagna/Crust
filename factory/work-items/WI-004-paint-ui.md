# WI-004: Minimal Desktop Paint UI

- **Status**: `done`
- **Crates**: `crust-app`
- **Branch / Commit**: `feat/paint-ui` (`9897963`, fast-forwarded to `main`)

## Scope
Build a fast, responsive, classic Paint-style GUI in `crust-app` using `eframe`
(`egui` + `glow`, pure-Rust GL loader with no compile-time X11/GTK header deps)
backed by `crust-core`.

## Requirements
1. **Testable Pure-Rust Application State (`state.rs`)**:
   - Separate `PaintAppState` (tool selection, primary/secondary colors, brush size,
     shape fill toggle, zoom level, active file path, dirty status, status message,
     new-canvas / resize / open-path / save-path modal state, active drag stroke
     preview, undo/redo integration) from thin `eframe::App` rendering glue so
     UI logic is unit-tested and workspace coverage stays >= 90%.
2. **Classic Minimal Layout**:
   - **Top menu bar**: `File` (`New...`, `Open...`, `Save`, `Save As...`, `Quit`),
     `Edit` (`Undo`, `Redo`, `Clear Canvas`, `Resize...`), `View` (`Zoom In`,
     `Zoom Out`, `Reset Zoom 100%`).
   - **Left tool palette**: `Pencil`, `Eraser`, `Fill`, `Line`, `Rect`, `Ellipse`,
     `Eyedropper`, plus brush size slider/presets (`1..64 px`) and `Filled` toggle
     for shapes.
   - **Color bar**: Primary (FG) & Secondary (BG) swatches with swap button,
     classic 16-color grid (`PALETTE_16`, left-click sets FG, right-click sets BG),
     and compact custom RGB color picker.
   - **Central viewport**: Scrollable, zoomable (`0.25x` to `16x`, nearest-neighbor
     crisp pixels via `TextureOptions::NEAREST`) canvas backed by a single dirty-flagged
     `egui::TextureHandle`, with live shape preview overlay during Line/Rect/Ellipse
     drags and subtle checkerboard behind transparent pixels.
   - **Bottom status bar**: Cursor `(x, y)` in canvas pixels, canvas `WxH`,
     active tool, zoom %, file path, and `*` dirty indicator.
3. **File Dialogs & Keyboard Shortcuts**:
   - Native file dialog via `rfd` (`default-features = false, features = ["xdg-portal"]`
     if clean in `deny.toml` and container build) OR built-in modal path prompt
     fallback if `rfd` introduces unacceptable C/dbus/license issues; verify in
     container gate!
   - Shortcuts: `Ctrl+Z` Undo, `Ctrl+Y` / `Ctrl+Shift+Z` Redo, `Ctrl+S` Save,
     `Ctrl+Shift+S` Save As, `Ctrl+O` Open, `Ctrl+N` New, `B` Pencil, `E` Eraser,
     `G` Fill, `L` Line, `R` Rect, `O` Ellipse, `I` Eyedropper, `[` / `]` brush size,
     `Ctrl+=` / `Ctrl+-` / `Ctrl+0` zoom.

## Acceptance Criteria
- [x] Compiles and passes `scripts/in-container just gate` (fmt, taplo, typos,
      editorconfig, gitleaks, clippy, nextest, doc, deny, machete, >= 90% coverage).
- [x] `cargo build --release --locked -p crust-app` succeeds cleanly.
- [x] Unit tests thoroughly verify `PaintAppState` tool switching, drawing drags,
      shape previews, undo/redo, zoom clamping, new/resize, and save/load flows.
