# Proposal: Import / Place Image onto Existing Canvas

## Why

GitHub issue `#188` requests the ability to import and place an additional PNG image onto the active canvas without replacing the existing document. Today, `File -> Open...` (`Canvas::load_png` / `open_png_bytes`) replaces the entire canvas and clears undo history, while `Edit -> Paste` relies on the OS or in-app clipboard. Users composing multi-image scenes (memes, stickers, collages) need a direct `Import / Place Image...` flow across Desktop GUI, WebAssembly, and CLI/OpenAPI/MCP that decodes a PNG, validates its bounds and memory budget, composites alpha cleanly, and behaves as a movable, cancellable, single-undo floating selection.

## What Changes

- **`crust-core` (`canvas-core`)**:
  - Add `Canvas::composite_region(&mut self, top_left: Point, patch: &SelectionBuffer) -> bool` and `Canvas::copy_rgba_with_composite_preview(&self, out: &mut Vec<u8>, top_left: Point, patch: &SelectionBuffer)` using integer-exact Porter-Duff `source-over` alpha compositing with safe bounds clipping, leaving `blit_region` and `copy_rgba_with_selection_preview` unchanged for existing selection copy/move/paste behavior.
- **`crust-cli`, `openapi/crust-api.yaml`, `crust-app/src/api/`, `crust-mcp` (`crust-cli`, `crust-api`, `crust-mcp`)**:
  - Add `crust-cli canvas place --path <file.png> [--at <x,y>] [--commit]` supporting both live HTTP sessions and `--file` headless execution.
  - Add `POST /v1/canvas/place` to `openapi/crust-api.yaml` and `crates/crust-app/src/api/` (`{ "path": "...", "at": { "x": 0, "y": 0 }, "commit": false }`), validating PNG bounds/budget, auto-expanding with `secondary_color` when needed, placing a floating alpha-composited selection (or committing immediately when `commit: true`), and returning structured JSON (`400`/`404`/`413`/`422` on invalid input without mutating state).
  - Add `canvas_place` to `crates/crust-mcp` delegating strictly via `crust-cli canvas place --json` with zero shell interpolation.
- **`crust-app` Desktop GUI & WebAssembly (`paint-ui`)**:
  - Add `File -> Import / Place Image...` (and `File: Import / Place Image...` in the Omni Bar command table `COMMANDS`) on Desktop and `wasm32`.
  - Desktop opens a new `ActiveModal::PlaceImagePath` modal (with path input, validation, and inline error) using `Canvas::load_png`; `wasm32` queues a new `WebFileIntent::PlacePicker` (`showOpenFilePicker` / `<input type="file" accept="image/png">` fallback) decoding via `Canvas::from_png_bytes`.
  - Insert the decoded PNG as a movable floating selection at `(0, 0)` with alpha-composited live preview (`copy_rgba_with_composite_preview`), auto-expanding the canvas with `secondary_color` if the placed image exceeds current canvas dimensions, committing on `Enter` / click outside / tool switch as a single undoable `History` step (`"Place Image"`), and cancelling cleanly on `Escape` (restoring pre-place dimensions and pixels).

Out of scope: non-PNG file import (JPEG/WebP/GIF) via the file picker, multi-layer document trees, or interactive scaling/rotation handles on floating selections beyond existing `Image` transforms.

## Cross-Spec Impact

- `canvas-core`: adds `Alpha-Composited Image Placement and Preview` (`Canvas::composite_region` and `Canvas::copy_rgba_with_composite_preview`), preserving existing `blit_region` and `copy_rgba_with_selection_preview` invariants.
- `png-io`: unchanged; `Import / Place Image...` and `canvas place` reuse `Canvas::load_png` (`MAX_PNG_FILE_BYTES`, `MAX_CANVAS_RGBA_BYTES`, `MAX_PNG_DIMENSION`) on native/CLI and `Canvas::from_png_bytes` (`MAX_CANVAS_RGBA_BYTES`, `MAX_PNG_DIMENSION`) on `wasm32`.
- `paint-ui`: adds `Import / Place Image onto Existing Canvas` covering `File -> Import / Place Image...`, Omni Bar entry, `ActiveModal::PlaceImagePath` (Desktop), `WebFileIntent::PlacePicker` (`wasm32`), alpha-composited floating selection lifecycle, `Enter`/click-outside single-undo commit, and `Escape` cancel.
- `crust-cli`: adds `Canvas Image Placement Subcommand` (`crust-cli canvas place --path <file.png> [--at <x,y>] [--commit]`) across live and `--file` headless modes.
- `crust-api`: adds `Canvas Image Placement Endpoint` (`POST /v1/canvas/place`) to `openapi/crust-api.yaml` and `crust-app/src/api/`.
- `crust-mcp`: adds `Canvas Image Placement Tool` (`canvas_place`) delegating through `crust-cli canvas place --json`.
- All other specs (`release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- **Desktop GUI (`crust-app`)**: `File -> Import / Place Image...` and Omni Bar `File: Import / Place Image...` open `ActiveModal::PlaceImagePath`, decode via `Canvas::load_png`, validate `max_texture_side` and `MAX_CANVAS_RGBA_BYTES`, and insert an alpha-composited floating selection at `(0, 0)` with `Enter`/click-outside single-undo commit and `Escape` cancel.
- **WebAssembly (`wasm32`)**: `File -> Import / Place Image...` and Omni Bar `File: Import / Place Image...` trigger `WebFileIntent::PlacePicker` (`showOpenFilePicker` / `<input type="file" accept="image/png">`), decode client-side via `Canvas::from_png_bytes` with zero network calls, and insert the identical alpha-composited floating selection with `Enter`/click-outside commit and `Escape` cancel.
- **CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)**: `crust-cli canvas place --path <file.png> [--at <x,y>] [--commit]`, `POST /v1/canvas/place`, and `canvas_place` (delegating through `crust-cli`) decode the PNG with `Canvas::load_png`, validate bounds/budget, auto-expand if needed, and alpha-composite at `--at` (default `0,0`), either as a floating selection or immediately committed (`--commit` / headless `--file`).
