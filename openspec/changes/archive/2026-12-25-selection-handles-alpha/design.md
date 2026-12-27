# Design: Selection Resize/Move Handles and Alpha Compositing

## 1. Core Pixel Buffer Resizing (`crust-core`)

Add `SelectionBuffer::resize_stretch(&self, new_width: u32, new_height: u32) -> Result<SelectionBuffer, CanvasError>` in `crates/crust-core/src/selection.rs`:
- Validates `(new_width, new_height)` via `Canvas::validate_dimensions(new_width, new_height)` (rejecting `0`, `> MAX_PNG_DIMENSION`, and `width * height * 4 > MAX_CANVAS_RGBA_BYTES`).
- Returns `self.clone()` when dimensions are unchanged.
- Otherwise resamples with nearest-neighbor integer floor mapping (`src_x = dst_x * old_w / new_w`, `src_y = dst_y * old_h / new_h`), matching `Canvas::resize_stretch` so pixel art and pasted memes scale crisply and deterministically.

## 2. Selection Resize Handles & Drag-to-Move (`crust-app`)

- **Drag-to-Move**: In `Tool::Select`, pointer press inside `active.bounds` lifts a stationary selection (if not yet floating, clearing origin with `secondary_color`) and enters `DragState::SelectionMove`, translating `floating.offset` and `active.bounds`.
- **8-Point Selection Resize Handles**:
  - Render 8 small square handles (`NW`, `N`, `NE`, `E`, `SE`, `S`, `SW`, `W`) on the active/floating selection border (distinct from outer canvas resize handles; inert behind open modals and text overlays).
  - Dragging a selection handle:
    1. Lifts a stationary selection into `FloatingSelection` (preserving `origin_snapshot` for `Escape` cancel, clearing origin with `secondary_color`).
    2. Captures the pre-drag selection `offset`, `patch`, and original aspect ratio.
    3. Computes target `(new_offset, new_w, new_h)` clamped to `>= 1` and validated against `MAX_PNG_DIMENSION` / `MAX_CANVAS_RGBA_BYTES`, keeping the opposite edge/corner pinned.
    4. When `Shift` is held on a corner handle (or edge handle), locks `(new_w, new_h)` to the original aspect ratio (`width / height`, minimum `1x1`).
    5. Updates a live non-mutating preview (`copy_rgba_with_composite_preview` when `composite_alpha` is `true`, else `copy_rgba_with_selection_preview`) without pushing `History`.
    6. On release, applies `patch.resize_stretch(new_w, new_h)` and updates `floating.offset` and `active.bounds`, keeping the selection floating so the user can move/resize again or commit (`Enter` / click outside / tool switch -> single `History` snapshot) or cancel (`Escape` -> restores `origin_snapshot`).
- **Alpha-Aware Paste**:
  - `place_pasted_patch` sets `composite_alpha = patch.has_transparency()` (or `true` when explicitly requested via API `alpha: true`), so transparent pasted images preserve underlying canvas pixels via `composite_region` / `copy_rgba_with_composite_preview` while opaque patches remain identical.

## 3. CLI / OpenAPI / MCP Parity

- **`POST /v1/selection/resize`**: Accepts `{ "width": u32, "height": u32 }`. Requires an active selection (`404`/`422` if none), validates dimensions (`400`/`413`/`422`), lifts stationary selection if needed, resizes `floating.patch` via `resize_stretch`, updates `bounds`, and returns `MutationResponse`.
- **`POST /v1/selection/paste`**: Extends `SelectionPasteRequest` with optional `width: Option<u32>`, `height: Option<u32>` (both required if resizing, `400` if only one is supplied), and `alpha: Option<bool>` (default `false`). Resizes patch before placement and sets `composite_alpha` when `alpha == Some(true)` (or when patch has transparency if unspecified).
- **`crust-cli`**:
  - `crust-cli select resize --width <W> --height <H> [--json]` (live mode -> `POST /v1/selection/resize`; headless mode -> usage/runtime error).
  - `crust-cli select paste [--at <x,y>] [--width <W> --height <H>] [--alpha] [--json]`.
- **`crust-mcp`**:
  - `selection_resize` (`width`, `height`, optional `file` rejected cleanly) -> `crust-cli select resize`.
  - `selection_paste` (`at`, `width`, `height`, `alpha`) -> `crust-cli select paste`.
