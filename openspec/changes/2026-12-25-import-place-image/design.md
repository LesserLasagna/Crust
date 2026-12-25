# Design: Import / Place Image onto Existing Canvas

## Overview

`Import / Place Image...` allows placing an external PNG onto the active canvas as a movable floating selection with Porter-Duff `source-over` alpha compositing, preserving the existing document, selection/undo ergonomics, and strict memory/dimension budgets across Desktop GUI, WebAssembly, and CLI/OpenAPI/MCP.

## Architecture & Key Decisions

### 1. Alpha-Composited Blit & Preview in `crust-core`

Existing `Canvas::blit_region` and `Canvas::copy_rgba_with_selection_preview` perform raw byte overwrites (`dst.copy_from_slice(src)`), which is appropriate for moving opaque rectangular canvas patches (`Tool::Select`), but would erase underlying canvas pixels wherever an imported PNG has `alpha == 0` or semi-transparent edges.

To preserve full backwards compatibility while supporting transparent stickers, memes, and collages:
- Add `Canvas::composite_region(&mut self, top_left: Point, patch: &SelectionBuffer) -> bool` in `crates/crust-core/src/selection.rs`.
- Add `Canvas::copy_rgba_with_composite_preview(&self, out: &mut Vec<u8>, top_left: Point, patch: &SelectionBuffer)` in `crates/crust-core/src/selection.rs`.
- Both share a private `composite_rgba_clipped(dst, dst_w, dst_h, top_left, patch)` helper performing exact integer Porter-Duff `source-over` blending on unpremultiplied RGBA8 pixels:
  - If `src_a == 255`: `out = src`.
  - If `src_a == 0`: `dst` is unchanged.
  - Otherwise (`1..=254`):
    - Using integer arithmetic (`u32`, rounded `(val + 127) / 255` or standard Porter-Duff over unpremultiplied RGBA8):
      - `inv_a = 255 - src_a`
      - `denom = src_a * 255 + dst_a * inv_a`
      - `out_a = (denom + 127) / 255`
      - When `denom == 0`, output `[0, 0, 0, 0]`.
      - Otherwise: `out_c = (src_c * src_a * 255 + dst_c * dst_a * inv_a + denom / 2) / denom` (exact `u32` arithmetic avoiding float nondeterminism and rounding bias).
- `composite_region` clips safely against canvas bounds (including negative `top_left`), marks `dirty` and returns `true` when at least one in-bounds pixel has `src_a > 0`, and is a clean no-op when completely out of bounds.

### 2. Floating Selection Compositing Mode in `PaintAppState`

In `crates/crust-app/src/state.rs` and `state/clipboard.rs`:
- Extend `FloatingSelection` with `composite_alpha: bool` (default `false` for `Tool::Select` drag-moves and existing clipboard moves, `true` for `Import / Place Image...` and `POST /v1/canvas/place`).
- When `composite_alpha` is `true`:
  - `display_rgba()` renders via `canvas.copy_rgba_with_composite_preview(&mut self.preview_rgba, offset, &patch)`.
  - `commit_floating_selection()` commits via `canvas.composite_region(offset, &patch)` and pushes a single labeled `History` snapshot (`"Place Image"`), preserving `"Place Image"` across pending-patch transforms (`Image` transforms on a floating placement).
- `place_imported_canvas(&mut self, imported: Canvas, at: Option<Point>) -> Result<(), String>` (shared by Desktop `ActiveModal::PlaceImagePath`, `wasm32` `place_png_bytes`, and `POST /v1/canvas/place`):
  1. Converts `imported` into a `SelectionBuffer` via `imported.copy_region(full)`.
  2. Computes `projected_w = self.canvas.width().max(patch.width())` and `projected_h = self.canvas.height().max(patch.height())`.
  3. Validates `validate_canvas_budget(projected_w, projected_h, self.max_texture_side)` BEFORE committing any active text entry or floating selection, or mutating `canvas` / `history`.
  4. Validates that `patch` at `origin` (`at.unwrap_or(Point::new(0, 0))`) intersects `projected_w x projected_h` via `SelectionRect::from_points_clamped`.
  5. Commits any active text entry / floating selection, cancels active stroke, and if `patch` exceeds current canvas dimensions, clones `origin_snapshot = Some(self.canvas.clone())` and resizes `self.canvas` with `self.secondary_color`.
  6. Activates `Tool::Select` and sets `self.selection` with `floating: Some(FloatingSelection { origin_snapshot, patch, offset: origin, action: "Place Image", composite_alpha: true })`.
  7. `Escape` (`cancel_selection`) restores `origin_snapshot` (if expanded) and discards the floating selection cleanly with zero history entry; `Enter`, tool switch, or clicking outside the selection—including clicks on the surrounding viewport outside the canvas and resize handles (`commit_floating_on_surrounding_click`) for full-canvas imports—commits as one `"Place Image"` undo step.

### 3. Desktop & WebAssembly UI Flows

- **Command Table (`crates/crust-app/src/state/commands.rs`)**:
  - Add `OmniCommand::PlaceImage` under category `"File"`, label `"Import / Place Image..."`, menu `"Import / Place Image..."`.
  - Renders in `File` menu right below `Open...` and appears in the Omni Bar (`File: Import / Place Image...`).
- **Desktop (`#[cfg(not(target_arch = "wasm32"))]`)**:
  - Selecting `File -> Import / Place Image...` opens `ActiveModal::PlaceImagePath { path_text: String::new(), error: None }` (consistent with `OpenPath` and `SaveAsPath`, avoiding new native-dialog crate dependencies).
  - Confirming decodes via `Canvas::load_png(path)` (enforcing `MAX_PNG_FILE_BYTES`, `MAX_PNG_DIMENSION`, `MAX_CANVAS_RGBA_BYTES`), then calls `place_imported_canvas(imported, None)`. Errors keep the modal open with inline `error` and leave the existing canvas untouched.
  - Unlike `File -> Open...`, `Import / Place Image...` does NOT trigger `ConfirmUnsaved` because it preserves the current document and adds a single undoable edit, and preserves any open `Place Text` draft until a valid PNG is actually placed.
- **WebAssembly (`#[cfg(target_arch = "wasm32")]`)**:
  - Selecting `File -> Import / Place Image...` queues `WebFileIntent::PlacePicker`.
  - `web_io.rs` opens the browser PNG file picker (`showOpenFilePicker` / `<input type="file" accept="image/png">` fallback) and delivers bytes to `PaintAppState::place_png_bytes(&mut self, bytes: &[u8])`.
  - `place_png_bytes` decodes via `Canvas::from_png_bytes(bytes)` and calls `place_imported_canvas(imported, None)`, surfacing any decode or budget error in `status_message` without mutating the canvas.

### 4. CLI, OpenAPI, and MCP Parity

- **CLI (`crust-cli`)**:
  - `crust-cli canvas place --path <file.png> [--at <x,y>] [--commit] [--json]`
  - Headless (`--file <target.png>`): loads target canvas, loads `--path <file.png>` via `Canvas::load_png`, auto-expands target canvas with `Color::WHITE` if placed image exceeds dimensions (matching headless `select paste` default fill), calls `canvas.composite_region(origin, &patch)`, saves target PNG, and prints structured JSON.
  - Live (`session.json` / `--url`): calls `POST /v1/canvas/place` with `{ "path": resolved_path, "at": { "x": ..., "y": ... }, "commit": ... }`.
- **OpenAPI (`openapi/crust-api.yaml`) & `crust-app/src/api/`**:
  - `POST /v1/canvas/place` accepts `CanvasPlaceRequest` (`path`: required non-empty string, `at`: optional `Point` defaulting to `(0, 0)`, `commit`: optional bool defaulting to `false`).
  - Validates `path` and decodes PNG via `Canvas::load_png` (returning `404`/`422`/`413`/`400` on missing/invalid/oversized files without mutating state), calls `place_imported_canvas`, and if `commit == true`, immediately commits the floating selection (`"Place Image"`).
- **MCP (`crust-mcp`)**:
  - Registers `canvas_place` tool (`path` required, optional `at`, optional `commit`, optional `file`), translating directly to `crust-cli canvas place --path <path> [--at <x>,<y>] [--commit] --json` via argv spawning with bounded timeout.
