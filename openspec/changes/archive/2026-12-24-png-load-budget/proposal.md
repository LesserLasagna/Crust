# Proposal: Enforce File Size and RGBA Memory Budget in PNG Loading

## Why

GitHub issue `#169` reports that `Canvas::load_png` performs an unbounded `std::fs::read` and delegates to `Canvas::from_png_bytes`, which passes `usize::MAX` as the RGBA8 memory budget to `Canvas::from_png_bytes_budgeted`. A large file or crafted PNG header within `MAX_PNG_DIMENSION` (`16_384 x 16_384` = `1 GiB` per buffer) can trigger multi-gigabyte allocations across desktop, WebAssembly, CLI, OpenAPI, and MCP entry points.

## What Changes

- Define `MAX_PNG_FILE_BYTES: u64 = 64 * 1024 * 1024` and the single `MAX_CANVAS_RGBA_BYTES: usize = 64 * 1024 * 1024` authority in `crates/crust-core/src/io.rs` (re-exported from `crust_core`); update `crust-app` consumers (`clipboard.rs`, `state/settings.rs`, `web_clipboard.rs`) to import it from `crust_core`.
- Add shared `pub fn read_limited_bytes(reader, max_bytes, initial_capacity)` in `crates/crust-core/src/io.rs` (re-exported from `crust_core` and reused by `crust-app/src/clipboard.rs`). It reserves `initial_capacity.min(max_bytes)` upfront, clamps dynamic growth strictly to `max_bytes`, retries `ErrorKind::Interrupted`, and probes EOF with a 1-byte stack sentinel so vector capacity never doubles past `max_bytes`.
- Replace unbounded `std::fs::read` in `Canvas::load_png` with private `read_png_file` bound strictly to `MAX_PNG_FILE_BYTES`, checking regular-file `metadata().len()` before allocating and passing it as `initial_capacity`. Guard `Canvas::save_png` against writing encoded PNG files exceeding `MAX_PNG_FILE_BYTES` before opening or truncating `path`.
- Enforce `MAX_CANVAS_RGBA_BYTES` in `Canvas::checked_byte_len` (aligning `Canvas::new`, `Canvas::from_rgba`, `Canvas::resize`, `Canvas::resize_stretch`, `Canvas::to_png_bytes`, and `Canvas::from_png_bytes_budgeted`) and in `Canvas::from_png_bytes` so saved canvases always match the default decode budget.
- Add unit and integration tests covering exact-capacity non-doubling reads, `Interrupted` retry and `max_bytes + 1` sentinel stop, oversized regular/sparse file rejection, aligned creation/resize/save/reopen budget behavior, and clean `IoError` display/source reporting.

Out of scope: adding new `IoError` variants (keeps enum non-breaking), modifying `crates/crust-core/src/tools.rs` or `crates/crust-app/src/app.rs`, or changing `crust-cli` / `crust-mcp` / `openapi/crust-api.yaml` schemas (all already propagate `IoError::to_string()` cleanly).

## Cross-Spec Impact

- `png-io`: updates `## Surface Parity`, modifies `Pre-Allocation Dimension Guard on PNG Decode` to include the `MAX_CANVAS_RGBA_BYTES` (`64 MiB`) default guard for `Canvas::from_png_bytes` and `Canvas::load_png`, and adds `Bounded File Read on PNG Load` covering `MAX_PNG_FILE_BYTES` (`64 MiB`), shared `read_limited_bytes`, metadata size-hint preservation, stack sentinel EOF probing, and pre-truncate `save_png` guarding.
- `canvas-core`: updates `Canvas Dimension Validation and Buffer Invariants` to enforce `MAX_CANVAS_RGBA_BYTES` (`64 MiB`) consistently across `Canvas::new`, `Canvas::from_rgba`, `Canvas::resize`, and `Canvas::resize_stretch`.
- `paint-ui`: updates `Built-In Modals and PNG File Lifecycle` and `Interactive Canvas Resize Handles and Preview` so `NewCanvas`, `ResizeCanvas`, and resize-handle commits document and enforce `width * height * 4 <= 64 MiB` alongside `1..=16384` per side, preserving canvas, undo history, and pending edits on rejection.
- All other specs (`crust-api`, `crust-cli`, `crust-mcp`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- Desktop GUI (`crust-app`): path-based `confirm_open_path` (`Canvas::load_png`) and `save_png` enforce both `MAX_PNG_FILE_BYTES` (`64 MiB` encoded-file cap) and `MAX_CANVAS_RGBA_BYTES` (`64 MiB` decoded RGBA8 budget), surfacing `IoError::to_string()` without truncating existing files. Resize modal and handle commits call `Canvas::validate_dimensions` before committing pending text/selection or touching canvas/history.
- WebAssembly (`wasm32`): byte-based `open_png_bytes` (`Canvas::from_png_bytes`) and `to_png_bytes` Blob downloads enforce `MAX_CANVAS_RGBA_BYTES` (`64 MiB`) and `MAX_PNG_DIMENSION` (`16_384`) without a path-only `MAX_PNG_FILE_BYTES` encoded-file cap; clipboard PNG payloads additionally enforce `MAX_CLIPBOARD_PNG_BYTES` (`32 MiB`).
- CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`): local file opens (`load_headless_canvas`, `exec_canvas_open`), saves (`save_png`), and CLI PNG exports (`format_png_output` with `--out`) enforce both `MAX_PNG_FILE_BYTES` and `MAX_CANVAS_RGBA_BYTES` before creating parent directories or overwriting destinations; `exec_canvas_resize` validates `Canvas::validate_dimensions` before committing pending edits.
