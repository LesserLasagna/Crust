# Proposal: Add Selection Resize/Move Handles and Alpha Compositing

## Why

GitHub issue `#190` requests making selected and pasted image regions directly manipulable on the canvas via drag-to-move, 8-point corner/edge resize handles (with `Shift` aspect-ratio lock), and alpha-aware compositing for RGBA regions with transparent pixels, alongside matching CLI/OpenAPI/MCP parameters for resizing and alpha-composited pasting.

## What Changes

- **`crust-core` (`canvas-core`)**:
  - Add `SelectionBuffer::resize_stretch(&self, new_width: u32, new_height: u32) -> Result<SelectionBuffer, CanvasError>` using nearest-neighbor integer floor mapping (`src = dst * old / new`), validating `1..=MAX_PNG_DIMENSION` and `MAX_CANVAS_RGBA_BYTES`.
- **`crust-cli`, `openapi/crust-api.yaml`, `crust-app/src/api/`, `crust-mcp` (`crust-cli`, `crust-api`, `crust-mcp`)**:
  - Add `POST /v1/selection/resize` (`{ "width": u32, "height": u32 }`), `crust-cli select resize --width <W> --height <H>`, and `crust-mcp` `selection_resize` to resize the active/floating selection (lifting a stationary selection into `FloatingSelection` if needed).
  - Extend `POST /v1/selection/paste`, `crust-cli select paste [--at <x,y>] [--width <W> --height <H>] [--alpha]`, and `crust-mcp` `selection_paste` with optional target `width`/`height` scaling and `alpha` (Porter-Duff `source-over` compositing).
- **`crust-app` Desktop GUI & WebAssembly (`paint-ui`)**:
  - Ensure dragging inside an active/floating selection moves the selected pixels instead of starting a new selection box.
  - Render 8 corner/edge resize handles (`NW`, `N`, `NE`, `E`, `SE`, `S`, `SW`, `W`) on active/floating selections on both Desktop and `wasm32`, scaling the selection live (holding `Shift` preserves aspect ratio, opposite anchor stays pinned), lifting stationary selections on first handle drag, committing on `Enter`/click-outside/tool-switch as a single `History` step, and cancelling cleanly on `Escape`.
  - Use alpha-blended compositing (`composite_alpha = true`) when pasting RGBA patches containing transparent pixels so transparent regions preserve underlying canvas pixels.

Out of scope: bilinear/bicubic resampling filters, free-angle rotation handles, or multi-layer selection stacks.

## Cross-Spec Impact

- `canvas-core`: adds `Selection Buffer Nearest-Neighbor Resizing` (`SelectionBuffer::resize_stretch`).
- `paint-ui`: adds `Interactive Selection Resize Handles and Alpha-Aware Paste` covering 8-point selection resize handles, `Shift` aspect-ratio lock, drag-to-move, `Escape` cancel, single-undo commit, and alpha-composited paste.
- `crust-cli`: adds `Selection Resize and Alpha-Aware Paste Subcommands` (`select resize` and `select paste --width/--height/--alpha`).
- `crust-api`: adds `Selection Resize and Alpha-Aware Paste Endpoints` (`POST /v1/selection/resize` and `POST /v1/selection/paste` `width`/`height`/`alpha` fields).
- `crust-mcp`: adds `Selection Resize and Alpha-Aware Paste Tools` (`selection_resize` and `selection_paste` `width`/`height`/`alpha` arguments).
- All other specs (`png-io`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- **Desktop GUI (`crust-app`)**: Interactive drag-to-move inside active selection, 8 corner/edge resize handles with `Shift` aspect-ratio lock, and alpha-blended preview/commit for transparent pasted/selected regions.
- **WebAssembly (`wasm32`)**: Identical interactive drag-to-move, 8 corner/edge resize handles with `Shift` aspect-ratio lock, and client-side alpha-blended preview/commit.
- **CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)**: `crust-cli select resize` / `select paste [--width --height --alpha]`, `POST /v1/selection/resize` / `POST /v1/selection/paste`, and `crust-mcp` `selection_resize` / `selection_paste` expose matching resize, position, and alpha-compositing controls.
