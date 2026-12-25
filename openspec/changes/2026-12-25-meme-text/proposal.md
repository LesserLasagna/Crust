# Proposal: Enhance Text Tool for Memes (Outline, Multi-Line Alignment, Drag-to-Move, Color Options)

## Why

GitHub issue `#191` requests upgrading the Text tool (`T`) so meme captions are readable over photos and easy to position. Today, `Canvas::draw_text` renders left-aligned text without an outline/stroke, the `Place Text` overlay uses a single-line input bound only to `primary_color`, and users cannot drag the live text preview on the canvas before committing.

## What Changes

- **`crust-core` (`canvas-core`)**:
  - Add `TextAlign` (`Left`, `Center`, `Right`) and `TextStyle` (carrying `color`, `font_size`, `align`, `outline_width`, `outline_color`) in `crates/crust-core/src/text.rs` (re-exported from `crust_core`).
  - Add `Canvas::draw_text_styled(origin, text, style)` and `Canvas::copy_rgba_with_text_preview_styled(out, origin, text, style)` (plus `text_extent_styled` / `text_bounds_styled`), supporting multi-line alignment within the widest line's extent and optional outline/stroke (`outline_width` clamped safely, e.g. `0..=8` px, drawn around each glyph pixel before the foreground fill), while keeping `draw_text` and `copy_rgba_with_text_preview` backwards-compatible.
- **`crust-cli`, `openapi/crust-api.yaml`, `crust-app/src/api/`, `crust-mcp` (`crust-cli`, `crust-api`, `crust-mcp`)**:
  - Extend `crust-cli draw text` with optional `--align <left|center|right>`, `--outline-width <N>`, and `--outline-color <HEX>` (preserving `--text`, `--x`, `--y`, `--color`, `--font-size` defaults).
  - Extend `POST /v1/draw/text` in `openapi/crust-api.yaml` and `crates/crust-app/src/api/` with optional `align` (`"left" | "center" | "right"`), `outline_width` (`0..=8`), and `outline_color` (`Color`).
  - Extend `crust-mcp` `draw_text` tool with optional `align`, `outline_width`, and `outline_color`, delegating strictly via `crust-cli draw text --json`.
- **`crust-app` Desktop GUI & WebAssembly (`paint-ui`)**:
  - Upgrade `Place Text` (`TextEntry` and `app/text_overlay.rs`) on Desktop and `wasm32` to support:
    - Multi-line text editing (`Shift+Enter` inserts newline, `Enter` or `Place` commits as a single `"Place Text"` undo step, `Escape` or `Cancel` discards).
    - Alignment selector (`Left`, `Center`, `Right`).
    - Foreground text color (`Text color:`) and outline width (`0..=8`) / outline color (`Outline color:`) controls inside the `Place Text` overlay.
    - Dragging the live text preview on the canvas to reposition `origin` before committing.

Out of scope: TrueType/OpenType system font loading, curved text paths, or drop-shadow blur filters.

## Cross-Spec Impact

- `canvas-core`: adds `Aligned and Outlined Multi-Line Text Rendering` (`TextAlign`, `TextStyle`, `draw_text_styled`, `copy_rgba_with_text_preview_styled`) while preserving existing `draw_text` and `copy_rgba_with_text_preview` invariants.
- `paint-ui`: modifies `Text Tool Placement Overlay` and `Text Commit and Cancel Lifecycle` to cover multi-line `Shift+Enter`, alignment, foreground/outline color & width controls, and canvas preview dragging across Desktop and `wasm32`.
- `crust-cli`: adds `Aligned and Outlined CLI Text Drawing` (`--align`, `--outline-width`, `--outline-color`).
- `crust-api`: adds `Aligned and Outlined Text Drawing Endpoint` (`align`, `outline_width`, `outline_color` on `POST /v1/draw/text`).
- `crust-mcp`: adds `Aligned and Outlined Text Drawing Tool` (`align`, `outline_width`, `outline_color` on `draw_text`).
- All other specs (`png-io`, `release-observability`, `alerting`, `error-insight`, `product-analytics`, `telemetry`, `code-review`, `factory-pipeline`, `quality-gate`): unchanged.

## Surface Parity

- **Desktop GUI (`crust-app`)**: Multi-line `Place Text` overlay (`Shift+Enter` newline, `Enter` commit), `Left`/`Center`/`Right` alignment, foreground & outline width/color controls, and dragging the live text preview on the canvas before commit.
- **WebAssembly (`wasm32`)**: Identical `Place Text` overlay, alignment, outline, color controls, and canvas preview dragging running 100% client-side.
- **CLI / OpenAPI / MCP (`crust-cli`, `openapi/crust-api.yaml`, `crust-mcp`)**: `crust-cli draw text`, `POST /v1/draw/text`, and `crust-mcp` `draw_text` accept optional `align`, `outline_width`, and `outline_color` alongside multi-line `\n` text.
