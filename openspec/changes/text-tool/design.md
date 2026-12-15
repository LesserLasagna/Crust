# Design: Text Tool

## Font and Rasterization (`crates/crust-core/src/text.rs`)

A new module (`pub mod text;`, re-exported from `lib.rs`) keeps `tools.rs` focused on shapes. No dependency is added: glyphs are a compiled-in `const` table.

- Glyph cell: `GLYPH_WIDTH = 5` columns by `GLYPH_HEIGHT = 8` rows (rows `0..=6` hold capitals and digits, row `7` holds descenders of `g j p q y`). Each row is one `u8` whose bit `4` is the leftmost column.
- `FONT_TABLE: [[u8; 8]; 95]` covers `' '..='~'`; any other character (except `\n`) draws `FALLBACK_GLYPH`, a hollow box. Lookup uses `char` arithmetic plus `.get()`, never `[i]`.
- Layout: advance `6` columns per character (one blank column), line height `10` rows; both multiplied by the scale.

```rust
pub const GLYPH_WIDTH: u32 = 5;
pub const GLYPH_HEIGHT: u32 = 8;
pub const MIN_FONT_SIZE: u32 = 8;
pub const MAX_FONT_SIZE: u32 = 128;
pub const DEFAULT_FONT_SIZE: u32 = 16;

#[must_use] pub const fn font_scale(font_size: u32) -> u32;          // clamp to [MIN, MAX], then / GLYPH_HEIGHT
#[must_use] pub const fn normalize_font_size(font_size: u32) -> u32; // font_scale * GLYPH_HEIGHT
#[must_use] pub fn text_extent(text: &str, font_size: u32) -> (u32, u32);

impl Canvas {
    pub fn draw_text(&mut self, origin: Point, text: &str, color: Color, font_size: u32) -> bool;
    pub fn copy_rgba_with_text_preview(&self, out: &mut Vec<u8>, origin: Point, text: &str, color: Color, font_size: u32);
}
```

- `font_size` is the glyph cell height in pixels. It is clamped to `[8, 128]` and rounded down to a multiple of `8`, so every font pixel becomes an integer `scale x scale` block and strokes stay even (classic crisp Paint text, no anti-aliasing).
- `text_extent` returns `(width, height)` of the laid-out block: `width = (max_chars_per_line * 6 - 1) * scale` (0 for empty lines), `height = (lines * 10 - 2) * scale`; an empty string returns `(0, 0)`. Arithmetic saturates.
- `draw_text` works in `i64`; a glyph whose scaled cell lies completely outside the canvas is skipped, and every block is clipped to the canvas, so work is bounded by the character count plus the visible pixels, and extreme origins (`i32::MIN`/`i32::MAX`) cannot overflow. It returns `true` when at least one pixel was written (and only then is the canvas marked dirty through `set_pixel`).
- `copy_rgba_with_text_preview` reuses the `copy_rgba_with_preview` pattern: copy `as_rgba()` into `out`, wrap it in a temporary `Canvas`, draw, and move the buffer back.
- `Tool::Text` joins the `Tool` enum; `apply_preview_shape` and `constrain_shape_end` treat it as a non-shape tool.

## Application State (`crates/crust-app/src/state/text.rs`)

- `TextEntry { origin: Point, text: String }` and new fields `PaintAppState::text_entry: Option<TextEntry>` and `font_size: u32` (default `DEFAULT_FONT_SIZE`).
- `begin_stroke` with `Tool::Text` and the primary button commits any open entry, then opens a new empty entry at the clicked point. The secondary button is ignored.
- `set_text_entry_text(&str)`, `set_font_size(u32)` (normalized through `normalize_font_size`) mark the texture dirty so the preview follows.
- `confirm_text_entry()` takes the entry and calls `draw_text` on a clone; when pixels were written it pushes the pre-edit canvas onto `History` once and installs the result, otherwise the canvas and history are untouched (empty or whitespace-only text, or text completely off-canvas).
- `cancel_text_entry()` drops the entry and never mutates the canvas.
- `display_rgba()` composites the entry through `copy_rgba_with_text_preview`; `text_entry_outline_rect()` returns the placement box (at least one glyph cell) for the viewport overlay.
- Lifecycle rules: `Escape` (`CancelOrCloseModal`) cancels the entry before anything else; `Enter` (`ConfirmSelection`) commits it; `set_tool` to another tool and `save()` commit it; `cancel_stroke()` (called by undo, redo, clear, transforms, and every modal opener) discards it.
- `status_bar_summary()` shows the font size instead of the brush size while `Tool::Text` is active (`Text (16 px)`).

## Viewport Wiring (`crates/crust-app/src/app.rs`, `crates/crust-app/src/app/text_overlay.rs`)

- `TOOLS` gains `Tool::Text`; `handle_shortcuts` maps the bare `T` key to `SelectTool(Tool::Text)`.
- After the viewport is drawn, `ui_text_overlay` shows an `egui::Window` titled `Place Text` fixed just below the placement box. It contains a `Text:` single-line field (focused when the entry opens), a `Font size:` slider, and `Place` / `Cancel` buttons. `Enter` in the field commits.
- The dashed outline helper used for selections is shared with the text placement box.

## Tests

- `text.rs` unit tests: font-size clamping and rounding, extents for empty, single-line, multi-line, and scaled text, exact pixel pattern of a known glyph at scale 1 and 2, descender row, fallback glyph, whitespace-only text returning `false` and leaving the canvas clean, clipping at canvas edges, extreme origins, and the preview leaving the canvas untouched while equal to the committed result.
- `state/tests/text.rs`: click opens an entry, preview equals commit, a single history snapshot that undo restores, `Escape` cancel leaves pixels and history unchanged, empty confirm is a no-op, tool switch and save commit, undo discards, secondary click ignored, font-size normalization, status bar.
- Headless GUI tests (`app/text_overlay.rs` and `tests/gui.rs`): `T` selects the tool, a canvas click opens `Place Text`, typing and `Enter` rasterize pixels in the primary color, `Escape` cancels without dirtying the canvas, and the font size slider is present.
