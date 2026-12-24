# Proposal: Enforce File Size and RGBA Memory Budget in PNG Loading

## Why

GitHub issue `#169` reports that `Canvas::load_png` performs an unbounded `std::fs::read` and delegates to `Canvas::from_png_bytes`, which passes `usize::MAX` as the RGBA8 memory budget to `Canvas::from_png_bytes_budgeted`. A large file or crafted PNG header within `MAX_PNG_DIMENSION` (`16_384 x 16_384` = `1 GiB` per buffer) can trigger multi-gigabyte allocations across desktop, WebAssembly, CLI, OpenAPI, and MCP entry points.

## What Changes

- Define `MAX_PNG_FILE_BYTES: u64 = 64 * 1024 * 1024` and `MAX_CANVAS_RGBA_BYTES: usize = 64 * 1024 * 1024` in `crates/crust-core/src/io.rs`.
- Replace unbounded `std::fs::read` in `Canvas::load_png` with `File::open` + metadata size check for regular files + bounded `Read::take(limit + 1)` via internal `read_file_limited` / `read_limited` helpers. Return `IoError::Io(std::io::Error::new(ErrorKind::InvalidData, ...))` when a file or stream exceeds `MAX_PNG_FILE_BYTES`.
- Enforce `MAX_CANVAS_RGBA_BYTES` by default in `Canvas::from_png_bytes` (and therefore `Canvas::load_png`) by calling `Canvas::from_png_bytes_budgeted(bytes, MAX_CANVAS_RGBA_BYTES)`. Keep `Canvas::from_png_bytes_budgeted(bytes, max_rgba_bytes)` unchanged for callers requiring explicit custom budgets.
- Add unit and integration tests covering valid PNG loads, oversized regular/sparse file rejection without full read, stream-level `.take(limit + 1)` bounding, oversized PNG dimensions rejected by the RGBA budget (including `4097x4096`), and clean `IoError` display/source reporting.

Out of scope: adding new `IoError` variants (keeps enum non-breaking), modifying `crust-app/src/clipboard.rs` or `crust-app/src/app.rs`, or changing `crust-cli` / `crust-mcp` / `openapi/crust-api.yaml` schemas (all already propagate `IoError::to_string()` cleanly).

## Cross-Spec Impact

- `png-io`: updates `## Surface Parity`, modifies `Pre-Allocation Dimension Guard on PNG Decode` to include the `MAX_CANVAS_RGBA_BYTES` (`64 MiB`) default guard for `Canvas::from_png_bytes` and `Canvas::load_png`, and adds `Bounded File Read on PNG Load` covering `MAX_PNG_FILE_BYTES` (`64 MiB`) via metadata check and `Read::take(limit + 1)`.
- `paint-ui`: unchanged (`open_png_bytes` and `confirm_open_path` already propagate `IoError` messages via `err.to_string()`).
- All other specs (`canvas-core`, `crust-api`, `crust-cli`, `crust-mcp`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- Desktop GUI (`crust-app`): `confirm_open_path` calls `Canvas::load_png`, enforcing both `MAX_PNG_FILE_BYTES` (`64 MiB`) and `MAX_CANVAS_RGBA_BYTES` (`64 MiB`), and surfaces `IoError::to_string()` in the Open modal and status bar.
- WebAssembly (`wasm32`): `open_png_bytes` calls `Canvas::from_png_bytes`, enforcing the identical `MAX_CANVAS_RGBA_BYTES` (`64 MiB`) RGBA8 decode budget on browser file picker and drag-and-drop PNG buffers.
- CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`): local file opens (`load_headless_canvas`, `exec_canvas_open`) call `Canvas::load_png`, inheriting both `MAX_PNG_FILE_BYTES` and `MAX_CANVAS_RGBA_BYTES` guards; `exec_canvas_open` maps `ErrorKind::NotFound` to HTTP 404 and oversized-file `ErrorKind::InvalidData` / RGBA overflow errors to HTTP 422 `open_failed`.
