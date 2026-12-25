# Design: Meme Text Tool Enhancements

## 1. Core Multi-Line Alignment & Outline Rendering (`crust-core/src/text.rs`)

- **`TextAlign`**: `Left` (default), `Center`, `Right`.
- **`TextStyle`**:
  - `color: Color`
  - `font_size: u32` (clamped/normalized to `8..=128` multiple of `8`)
  - `align: TextAlign`
  - `outline_width: u32` (clamped to `0..=8` px; `0` disables outline)
  - `outline_color: Color`
- **Layout & Alignment**:
  - Split `text` on `\n` (empty string -> no-op returning `false`; whitespace-only -> no-op returning `false`).
  - Compute each line's width (`line_chars * 6 * scale - scale` or `line_chars * 6 * scale`) and `max_width` across all lines.
  - Line horizontal offset `line_x`:
    - `Left`: `origin.x`
    - `Center`: `origin.x + (max_width - line_width) / 2`
    - `Right`: `origin.x + (max_width - line_width)`
- **Outline / Stroke Pass**:
  - When `outline_width > 0`: for every lit glyph pixel block `(px, py)` of size `scale x scale`, stamp `outline_color` across offsets `dx in -w..=w, dy in -w..=w` (with `dx*dx + dy*dy <= w*w` or square neighborhood; circular distance `dx*dx + dy*dy <= w*w` produces clean rounded meme outlines) onto the canvas/preview buffer, clipped safely to canvas bounds.
  - Then render the foreground glyph blocks in `style.color` on top so the foreground is always crisp and never occluded by the outline.
- **Bounds & Preview**:
  - `text_extent_styled(text, style)` returns `(width, height)` including `2 * outline_width` padding when non-empty and `outline_width > 0` (or `(0, 0)` when empty).
  - `copy_rgba_with_text_preview_styled(out, origin, text, style)` produces pixel-identical output to `draw_text_styled` without mutating `self` or `self.is_dirty()`.

## 2. Interactive `Place Text` Overlay & Preview Drag (`crust-app`)

- **`TextEntryState` (`crates/crust-app/src/state.rs` & `state/text.rs`)**:
  - Add `color: Color` (initialized from `self.primary_color`), `align: TextAlign` (default `Left`), `outline_width: u32` (default `0`), `outline_color: Color` (default `Color::BLACK`).
  - `display_rgba()` renders via `canvas.copy_rgba_with_text_preview_styled(&mut self.preview_rgba, entry.origin, &entry.text, style)`.
  - `confirm_text_entry()` commits via `canvas.draw_text_styled(entry.origin, &entry.text, style)` and pushes a single `"Place Text"` `History` snapshot only when pixels change.
- **Multi-line & Controls (`crates/crust-app/src/app/text_overlay.rs`)**:
  - Replace single-line `text_edit_singleline` with `text_edit_multiline` (preserving `Enter` to commit and `Shift+Enter` to insert `\n`, or `Place` button).
  - Add compact controls inside `Place Text`:
    - Alignment toggle (`Left`, `Center`, `Right`).
    - Font size (`8..=128`), Foreground color swatch/picker, Outline width (`0..=8`), Outline color swatch/picker.
- **Drag-to-Move Preview on Canvas (`crates/crust-app/src/app/viewport.rs` & `state.rs`)**:
  - When `Tool::Text` is active and `text_entry` is open, pressing primary button inside the live text preview bounding box starts a `TextDrag` (recording grab offset) and updates `entry.origin` as the pointer drags, without committing or mutating `canvas` until `Enter`/`Place`/outside-click. Clicking outside the preview box commits the current draft (if non-empty) and opens a new draft at the clicked point, matching existing behavior.

## 3. CLI / OpenAPI / MCP Parity

- **`POST /v1/draw/text`** (`openapi/crust-api.yaml` & `crates/crust-app/src/api/`):
  - Optional fields: `align` (`"left" | "center" | "right"`, default `"left"`), `outline_width` (integer `0..=8`, default `0`), `outline_color` (`Color`, default black). Reject invalid `align` or `outline_width > 8` with `400`/`422`.
- **`crust-cli draw text`**:
  - Optional flags: `--align <left|center|right>`, `--outline-width <0..=8>`, `--outline-color <HEX>`.
- **`crust-mcp` `draw_text`**:
  - Optional properties: `align`, `outline_width`, `outline_color`, translated directly to `crust-cli draw text` argv flags + `--json`.
