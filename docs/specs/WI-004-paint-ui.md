# Technical Specification: WI-004 — Minimal Desktop Paint UI

- **Work Item**: [WI-004](../../factory/work-items/WI-004-paint-ui.md)
- **Crate**: `crust-app` (`crates/crust-app`)
- **Target Branch**: `feat/paint-ui`
- **Depends On**: `WI-002` (`crust-core` canvas/tools/history), `WI-003` (`crust-core` PNG I/O)
- **External Dependencies**: `eframe` (pure-Rust `glow` backend, no compile-time GTK/X11 C headers)

## 1. Triage Summary

- **Affected crate**: `crust-app` (and root `deny.toml` + `Cargo.lock`).
- **GUI dependency choice (container-clean)**:
  - Use `eframe` with `default-features = false` and pure-Rust features:
    `eframe = { version = "...", default-features = false, features = ["default_fonts", "glow", "x11", "wayland"] }`
  - Omit `persistence` (unneeded `ron`/`serde` bloat) and `accesskit` (avoids heavy accessibility/DBus tree if not required).
  - Both `x11` (`x11rb`) and `wayland` (`wayland-client` / `smithay-client-toolkit` with runtime `dlopen`) plus `glow` (`glutin` with runtime `dlopen`) are pure-Rust at compile time and require **no** `libgtk-3-dev`, `libx11-dev`, `libwayland-dev`, or `libgl-dev` C headers inside `rust-devcontainer`.
- **File Open / Save As dialog decision**:
  - Use a **built-in `egui` modal path prompt** (`OpenPath` and `SaveAsPath` modals in `PaintAppState`) as the primary dialog mechanism.
  - Do **not** add `rfd` unless explicitly requested and verified conflict-free: `rfd`'s `gtk3` feature requires C GTK headers (fails in `rust-devcontainer`), and `xdg-portal` pulls `ashpd`/`zbus`/async runtime dependencies. A built-in `egui` modal path prompt is 100% pure-Rust, container-clean, offline-safe, and directly unit-testable in `PaintAppState`.
- **`deny.toml` license & ban considerations**:
  - `eframe` / `egui` / `winit` / `glow` / `glutin` / `wayland-*` / `x11rb` transitively use permissive licenses beyond `MIT` and `Apache-2.0`, typically including `Zlib`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, and `Unicode-3.0` (and occasionally `MPL-2.0` or `BSL-1.0`).
  - **Rule for implementer**: Run `cargo deny --offline check bans licenses sources` inside `scripts/in-container`. Add **only** the permissive licenses actually required by the resolved `Cargo.lock` graph to `deny.toml` `[licenses].allow`, with comments noting the requiring crates. If `[bans]` reports an unavoidable duplicate version from `eframe`'s transitive graph, escalate before adding any `[bans].skip` entry.
- **Lint & Coverage Constraints (`Cargo.lints.toml`)**:
  - `unsafe_code = "forbid"`, `missing_docs = "warn"`, `unreachable_pub = "warn"`, zero `unwrap`/`expect`/`panic`/unchecked `[i]` indexing in non-test code.
  - Because `crust-app` is a binary crate (`[[bin]] name = "crust"`), internal modules use `pub(crate)` visibility to satisfy `unreachable_pub`.
  - **Coverage strategy (`>= 90%`)**: `eframe::run_native` and `eframe::App::update` require a live display/GL context and are not executed in headless `nextest`. Keep `app.rs` and `main.rs` ultra-thin declarative view/bootstrap glue, and place **all** application state, tool dispatch, stroke lifecycle, preview buffer management, coordinate mapping, zoom logic, palette/RGB editing, modal validation, file I/O orchestration, keyboard shortcut handling, and status formatting in `state.rs` (`PaintAppState`), thoroughly unit-tested to `>= 95%` line coverage.

## 2. Module Layout (`crates/crust-app/src/`)

- `state.rs`: `PaintAppState`, `DragState`, `ActiveModal`, `PointerButton`, `ShortcutCommand`, zoom/brush/canvas constants, and comprehensive unit tests.
- `app.rs`: Thin `PaintApp` struct wrapping `PaintAppState` + `Option<egui::TextureHandle>` implementing `eframe::App` (menu bar, left tool panel, color bar, central scrollable/zoomable viewport with checkerboard + `TextureOptions::NEAREST`, modal windows, bottom status bar, and `egui` input-to-`ShortcutCommand` mapping).
- `main.rs`: Minimal entry point configuring `eframe::NativeOptions` (window title, initial size, min size) and launching `PaintApp`.

## 3. Public / Crate-Internal API (`state.rs`)

### 3.1 Constants and Supporting Types

```rust
pub(crate) const DEFAULT_CANVAS_WIDTH: u32 = 800;
pub(crate) const DEFAULT_CANVAS_HEIGHT: u32 = 600;
pub(crate) const MIN_ZOOM: f32 = 0.25;
pub(crate) const MAX_ZOOM: f32 = 16.0;
pub(crate) const DEFAULT_ZOOM: f32 = 1.0;
pub(crate) const MIN_BRUSH_SIZE: u16 = 1;
pub(crate) const MAX_BRUSH_SIZE: u16 = 64;
pub(crate) const BRUSH_PRESETS: [u16; 6] = [1, 2, 4, 8, 16, 32];
pub(crate) const ZOOM_PRESETS: [f32; 7] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointerButton {
    Primary,
    Secondary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DragState {
    /// Freehand Pencil or Eraser stroke already committed step-by-step.
    Stroke {
        last_point: Point,
        color: Color,
    },
    /// Deferred shape preview (`Line`, `Rect`, `Ellipse`) committed on release.
    Shape {
        tool: Tool,
        start: Point,
        current: Point,
        color: Color,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActiveModal {
    None,
    NewCanvas {
        width_text: String,
        height_text: String,
        error: Option<String>,
    },
    ResizeCanvas {
        width_text: String,
        height_text: String,
        error: Option<String>,
    },
    OpenPath {
        path_text: String,
        error: Option<String>,
    },
    SaveAsPath {
        path_text: String,
        error: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShortcutCommand {
    Undo,
    Redo,
    Save,
    SaveAs,
    Open,
    New,
    SelectTool(Tool),
    DecreaseBrushSize,
    IncreaseBrushSize,
    ZoomIn,
    ZoomOut,
    ResetZoom,
    CancelOrCloseModal,
}
```

### 3.2 `PaintAppState`

```rust
#[derive(Debug)]
pub(crate) struct PaintAppState {
    pub(crate) canvas: Canvas,
    pub(crate) history: History,
    pub(crate) tool: Tool,
    pub(crate) style: StrokeStyle,
    pub(crate) primary_color: Color,
    pub(crate) secondary_color: Color,
    pub(crate) zoom: f32,
    pub(crate) active_path: Option<PathBuf>,
    pub(crate) status_message: String,
    pub(crate) cursor_pos: Option<Point>,
    pub(crate) modal: ActiveModal,
    pub(crate) drag: Option<DragState>,
    pub(crate) texture_dirty: bool,
    pub(crate) should_quit: bool,
    preview_buf: Vec<u8>,
}
```

Required methods on `PaintAppState`:

1. **Initialization**:
   - `pub(crate) fn new() -> Self` (`Default`): `800x600` `Color::WHITE` canvas (`is_dirty() == false`), `History::default()`, `Tool::Pencil`, `StrokeStyle { size: 1, filled: false }`, `primary_color = Color::BLACK`, `secondary_color = Color::WHITE`, `zoom = 1.0`, `modal = ActiveModal::None`, `texture_dirty = true`.
   - `pub(crate) fn with_canvas(canvas: Canvas) -> Self`: deterministic constructor for tests.
2. **Tools, Colors, Brush, Zoom**:
   - `pub(crate) fn set_tool(&mut self, tool: Tool)`: cancels any active `DragState::Shape` (setting `texture_dirty = true`), clears `DragState::Stroke`, updates `self.tool`.
   - `pub(crate) fn set_brush_size(&mut self, size: u16)`: clamps `size` to `[MIN_BRUSH_SIZE, MAX_BRUSH_SIZE]`.
   - `pub(crate) fn increment_brush_size(&mut self)` / `decrement_brush_size(&mut self)`.
   - `pub(crate) fn set_filled(&mut self, filled: bool)`.
   - `pub(crate) fn set_primary_color(&mut self, color: Color)` / `set_secondary_color(&mut self, color: Color)`.
   - `pub(crate) fn swap_colors(&mut self)`.
   - `pub(crate) fn set_zoom(&mut self, zoom: f32)`: if `!zoom.is_finite()`, resets to `DEFAULT_ZOOM`; otherwise clamps to `[MIN_ZOOM, MAX_ZOOM]`.
   - `pub(crate) fn zoom_in(&mut self)` / `zoom_out(&mut self)` / `reset_zoom(&mut self)`: `zoom_in` advances to the next preset in `ZOOM_PRESETS` strictly greater than `self.zoom` (clamped at `16.0`); `zoom_out` steps to the previous preset strictly less than `self.zoom` (clamped at `0.25`).
   - `pub(crate) fn canvas_point_from_offset(&self, rel_x: f32, rel_y: f32) -> Option<Point>`: maps viewport-local logical pixel offset `(rel_x, rel_y)` divided by `self.zoom` (`.floor()`) to `Point` safely without UB on non-finite/out-of-range floats, returning `None` if `rel_x`/`rel_y` is non-finite or `self.zoom <= 0.0`.
3. **Pointer & Drawing Lifecycle**:
   - `pub(crate) fn set_cursor_pos(&mut self, point: Option<Point>)`: updates status-bar cursor coordinates (stores `Some(p)` only when `self.canvas.in_bounds(p.x, p.y)`, else `None`).
   - `pub(crate) fn begin_stroke(&mut self, point: Point, button: PointerButton)`:
     - Color selection:
       - `Tool::Eraser` -> `self.secondary_color`
       - `PointerButton::Primary` -> `self.primary_color`
       - `PointerButton::Secondary` -> `self.secondary_color`
     - `Tool::Pencil | Tool::Eraser`: push `self.canvas` to `self.history`, call `draw_brush_stamp`, set `self.drag = Some(DragState::Stroke { last_point: point, color })`, set `texture_dirty = true`.
     - `Tool::Fill`: if `self.canvas.get_pixel(point.x, point.y).is_some_and(|c| c != color)`, push `self.canvas` to `self.history`, call `flood_fill(point, color)`, set `texture_dirty = true`. (Same-color or out-of-bounds fill does not push history.)
     - `Tool::Eyedropper`: if `let Some(picked) = self.canvas.pick_color(point)`, assign to `primary_color` (`Primary`) or `secondary_color` (`Secondary`) without mutating canvas or history.
     - `Tool::Line | Tool::Rect | Tool::Ellipse`: set `self.drag = Some(DragState::Shape { tool, start: point, current: point, color })`, set `texture_dirty = true` (do **not** mutate `canvas` or push `history` yet).
   - `pub(crate) fn continue_stroke(&mut self, point: Point)`:
     - `DragState::Stroke { last_point, color }`: call `self.canvas.draw_line(last_point, point, color, self.style)`, update `last_point = point`, set `texture_dirty = true`.
     - `DragState::Shape { current, .. }`: update `current = point`, set `texture_dirty = true`.
     - `None` + `Tool::Eyedropper`: optionally no-op (or update color only while pressed if tracked).
   - `pub(crate) fn end_stroke(&mut self)`:
     - If `DragState::Shape { tool, start, current, color }`: push `self.canvas` to `self.history`, commit `draw_line`/`draw_rect`/`draw_ellipse`, set `texture_dirty = true`.
     - Clears `self.drag = None`.
   - `pub(crate) fn cancel_stroke(&mut self)`:
     - Clears `self.drag = None`; if a `Shape` preview was active, sets `texture_dirty = true` without modifying `canvas` or `history`.
   - `pub(crate) fn display_rgba(&mut self) -> &[u8]`:
     - If `self.drag` is `Some(DragState::Shape { tool, start, current, color })`, calls `self.canvas.copy_rgba_with_preview(&mut self.preview_buf, tool, start, current, color, self.style)` and returns `&self.preview_buf`.
     - Otherwise returns `self.canvas.as_rgba()`.
4. **Edit Actions**:
   - `pub(crate) fn undo(&mut self) -> bool`: cancels active `DragState::Shape`, calls `self.history.undo(&mut self.canvas)`; if `true`, sets `texture_dirty = true` and updates `status_message`.
   - `pub(crate) fn redo(&mut self) -> bool`: cancels active `DragState::Shape`, calls `self.history.redo(&mut self.canvas)`; if `true`, sets `texture_dirty = true` and updates `status_message`.
   - `pub(crate) fn clear_canvas(&mut self)`: cancels active drag, pushes `self.canvas` to `self.history`, calls `self.canvas.clear(self.secondary_color)`, sets `texture_dirty = true`.
5. **Modals & File I/O**:
   - `pub(crate) fn open_new_modal(&mut self)`: initializes `NewCanvas` with current canvas dimensions as strings (`error: None`).
   - `pub(crate) fn confirm_new_canvas(&mut self)`: parses `width_text` and `height_text` (`trim().parse::<u32>()`), builds `Canvas::new(w, h, Color::WHITE)`. On `Ok(c)`: sets `self.canvas = c`, `self.history.clear()`, `self.active_path = None`, `self.drag = None`, `self.texture_dirty = true`, `self.modal = ActiveModal::None`, updates `status_message`. On parse/`CanvasError`: sets `error = Some(...)`, keeps modal open.
   - `pub(crate) fn open_resize_modal(&mut self)`: initializes `ResizeCanvas` with current canvas dimensions (`error: None`).
   - `pub(crate) fn confirm_resize_canvas(&mut self)`: parses `width_text` and `height_text`. Validates `new_w != 0 && new_h != 0`. If `new_w == self.canvas.width() && new_h == self.canvas.height()`, closes modal cleanly without pushing history. Otherwise builds/validates via a pre-snapshot or clones `self.canvas`, calls `resize(new_w, new_h, self.secondary_color)`; only pushes pre-resize snapshot to `self.history` when `resize` succeeds! Sets `texture_dirty = true`, closes modal, updates `status_message`; on error, keeps modal open with `error`.
   - `pub(crate) fn open_load_modal(&mut self)`: opens `OpenPath` prefilled with current `active_path` string (or empty string), `error: None`.
   - `pub(crate) fn confirm_open_path(&mut self)`: trims `path_text`; if empty sets `error = Some("Enter a file path".to_owned())`. Otherwise calls `Canvas::load_png(&path)`. On `Ok(loaded)`: sets `self.canvas = loaded`, `self.history.clear()`, `self.active_path = Some(PathBuf::from(trimmed))`, `self.drag = None`, `self.texture_dirty = true`, closes modal, updates `status_message`. On `Err(err)`: keeps modal open with `error = Some(err.to_string())` and updates `status_message`.
   - `pub(crate) fn save(&mut self)`: if `self.active_path` is `Some(path)`, calls `self.canvas.save_png(path)`; on `Ok(())`, calls `self.canvas.mark_clean()`, updates `status_message`; on `Err(err)`, sets `status_message` to error text. If `active_path` is `None`, calls `self.open_save_as_modal()`.
   - `pub(crate) fn open_save_as_modal(&mut self)`: opens `SaveAsPath` prefilled with current `active_path` (or `"untitled.png"`), `error: None`.
   - `pub(crate) fn confirm_save_as_path(&mut self)`: trims `path_text`; if empty sets `error`. Otherwise calls `self.canvas.save_png(&path)`. On `Ok(())`: `self.canvas.mark_clean()`, sets `self.active_path = Some(PathBuf::from(trimmed))`, closes modal, updates `status_message`. On `Err(err)`: keeps modal open with `error`.
   - `pub(crate) fn close_modal(&mut self)`: sets `self.modal = ActiveModal::None`.
6. **Shortcuts & Status Bar**:
   - `pub(crate) fn handle_shortcut(&mut self, cmd: ShortcutCommand)`:
     - When `self.modal != ActiveModal::None`: only `ShortcutCommand::CancelOrCloseModal` (`Escape`) is acted upon (closing the modal); all other shortcuts (especially single-letter tool keys `B/E/G/L/R/O/I` and `[/]`) are ignored so text entry in modals is never hijacked.
     - When `self.modal == ActiveModal::None`: executes the corresponding state mutation (`Undo`, `Redo`, `Save`, `SaveAs`, `Open`, `New`, `SelectTool`, `DecreaseBrushSize`, `IncreaseBrushSize`, `ZoomIn`, `ZoomOut`, `ResetZoom`, or `CancelOrCloseModal` cancelling active stroke).
   - `pub(crate) fn status_bar_summary(&self) -> String` and `pub(crate) fn window_title(&self) -> String`:
     - Status bar includes: cursor `(x, y)` or `(-, -)`, `WxH`, active tool name, zoom % (`round` as integer `%`), file name/path (or `"Untitled"`), and `"*"` suffix when `self.canvas.is_dirty()`.

## 4. UI Layout & Rendering Rules (`app.rs`)

1. **Top Menu Bar (`egui::TopBottomPanel::top`)**:
   - `File`: `New...` (`Ctrl+N`), `Open...` (`Ctrl+O`), `Save` (`Ctrl+S`), `Save As...` (`Ctrl+Shift+S`), `Quit` (triggers `ViewportCommand::Close` via `state.should_quit`).
   - `Edit`: `Undo` (`Ctrl+Z`, enabled when `history.can_undo()`), `Redo` (`Ctrl+Y`, enabled when `history.can_redo()`), `Clear Canvas`, `Resize...`.
   - `View`: `Zoom In` (`Ctrl+=`), `Zoom Out` (`Ctrl+-`), `Reset Zoom 100%` (`Ctrl+0`).
2. **Left Tool Panel (`egui::SidePanel::left`)**:
   - Selectable buttons for `Pencil`, `Eraser`, `Fill`, `Line`, `Rect`, `Ellipse`, `Eyedropper`.
   - Brush size slider (`1..=64`) + `BRUSH_PRESETS` quick buttons (`1, 2, 4, 8, 16, 32`).
   - `Filled` checkbox (enabled/shown clearly for `Rect` and `Ellipse`).
   - Color bar section (either at the bottom of the left panel or in a dedicated horizontal color bar panel):
     - Primary (FG) and Secondary (BG) color swatches + `Swap` button.
     - 16-color grid from `PALETTE_16`: left-click (`clicked_by(PointerButton::Primary)`) sets FG, right-click (`clicked_by(PointerButton::Secondary)`) sets BG.
     - Compact RGB picker (`egui::color_picker::color_edit_button_srgba` or compact `u8` R/G/B/A sliders) for Primary color.
3. **Bottom Status Bar (`egui::TopBottomPanel::bottom`)**:
   - Displays `state.status_bar_summary()` and `state.status_message`.
4. **Central Viewport (`egui::CentralPanel`)**:
   - `egui::ScrollArea::both()` containing the zoomed canvas rect (`[width * zoom, height * zoom]`).
   - Draw a subtle checkerboard pattern in the canvas rect behind the image (using `painter.rect_filled` or a small tiled `TextureOptions::NEAREST` checkerboard texture) so transparent pixels are clearly visible.
   - Maintain one `egui::TextureHandle` updated only when `state.texture_dirty` is `true` via `ColorImage::from_rgba_unmultiplied([w, h], state.display_rgba())` with `TextureOptions::NEAREST` for crisp pixel-art rendering at all zoom levels.
   - Sense `ClickAndDrag` (`Sense::click_and_drag()`): map pointer position relative to the canvas image origin via `state.canvas_point_from_offset` to `set_cursor_pos`, `begin_stroke`, `continue_stroke`, and `end_stroke`.
5. **Modal Windows (`egui::Window`)**:
   - Rendered when `state.modal != ActiveModal::None` for `NewCanvas`, `ResizeCanvas`, `OpenPath`, and `SaveAsPath`, displaying any validation/I/O `error` inline and `OK` / `Cancel` buttons (`Enter` confirms, `Escape` cancels).
6. **Keyboard Shortcut Mapping**:
   - Read once per frame when `!ctx.wants_keyboard_input()` (for single-key shortcuts) and map to `ShortcutCommand`:
     - `Ctrl+Z` -> `Undo`; `Ctrl+Y` or `Ctrl+Shift+Z` -> `Redo`
     - `Ctrl+S` -> `Save`; `Ctrl+Shift+S` -> `SaveAs`; `Ctrl+O` -> `Open`; `Ctrl+N` -> `New`
     - `B` -> `Pencil`; `E` -> `Eraser`; `G` -> `Fill`; `L` -> `Line`; `R` -> `Rect`; `O` -> `Ellipse`; `I` -> `Eyedropper`
     - `[` -> `DecreaseBrushSize`; `]` -> `IncreaseBrushSize`
     - `Ctrl+=` / `Ctrl+Plus` -> `ZoomIn`; `Ctrl+-` -> `ZoomOut`; `Ctrl+0` -> `ResetZoom`
     - `Escape` -> `CancelOrCloseModal`

## 5. Required Unit Tests (`state.rs`)

Unit tests in `crates/crust-app/src/state.rs` must verify:

1. **Initialization & Defaults**: `800x600` white clean canvas, `Pencil`, size `1`, FG black, BG white, `1.0` zoom.
2. **Tool Switching & Brush/Zoom Clamping**:
   - Tool selection cancels active `Shape` preview without mutating canvas.
   - `set_brush_size(0)` clamps to `1`, `set_brush_size(999)` clamps to `64`, `increment`/`decrement` boundaries.
   - `set_zoom` clamps `< 0.25`, `> 16.0`, and handles `NaN`/`INFINITY`; `zoom_in`, `zoom_out`, `reset_zoom` step cleanly through `ZOOM_PRESETS`.
   - `canvas_point_from_offset` handles zoom scaling, negative offsets, and non-finite inputs.
3. **Drawing Drags & Shape Previews**:
   - `Pencil` press + drag + release commits continuous line and pushes 1 undo snapshot.
   - `Eraser` paints with `secondary_color`.
   - `Fill` fills enclosed area and pushes history; same-color or out-of-bounds fill pushes no history.
   - `Eyedropper` left-click sets `primary_color`, right-click sets `secondary_color`, leaves canvas clean.
   - `Line`, `Rect`, `Ellipse` drags: during drag, `display_rgba()` shows preview while `canvas.as_rgba()` and `canvas.is_dirty()` remain unchanged; `end_stroke()` commits to `canvas` and pushes 1 undo snapshot; `cancel_stroke()` discards preview cleanly.
4. **Undo/Redo & Clear/Swap**:
   - `undo` / `redo` across strokes, `clear_canvas` (paints `secondary_color` and is undoable), `swap_colors`.
5. **Modals & PNG File Flows**:
   - `NewCanvas`: valid dimensions reset canvas/history/path; `0` or non-numeric input keeps modal open with `error`.
   - `ResizeCanvas`: valid resize preserves pixels and pushes undoable snapshot; same-size resize is a no-op; invalid input keeps modal open with `error` without pushing history.
   - `SaveAsPath` -> `save()` -> `OpenPath` round-trip using a temporary path in `std::env::temp_dir()` (cleaned up after test): verifies `active_path`, `is_dirty()` cleared on save, dirty indicator `*` after edit, and error handling for empty path / missing file.
6. **Shortcuts & Status Bar**:
   - All `ShortcutCommand` variants work when `modal == None`.
   - When a modal is open, tool/zoom/edit shortcuts are suppressed while `CancelOrCloseModal` closes the modal.
   - `status_bar_summary()` and `window_title()` reflect cursor `(x, y)` vs `(-, -)`, `WxH`, tool, zoom %, path/Untitled, and `*` dirty indicator.
