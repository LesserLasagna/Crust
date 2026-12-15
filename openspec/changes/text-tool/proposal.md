# Proposal: Text Tool

## Why

GitHub issue `#1` asks for the classic Paint Text tool: click on the canvas, type text with a configurable font size, see a live preview, and rasterize the glyphs into canvas pixels in the primary color as one undoable edit.

## What Changes

- Add `Tool::Text` to `crates/crust-core` and a new `text` module with a built-in, pure-Rust 5x8 bitmap font covering printable ASCII (`' '..='~'`) plus a hollow-box fallback glyph for every other character:
  - `Canvas::draw_text(origin, text, color, font_size) -> bool` rasterizes crisp, nearest-neighbor glyphs with bounds clipping and reports whether any pixel was written.
  - `Canvas::copy_rgba_with_text_preview(...)` renders the same pixels into a reusable buffer without mutating the canvas or its dirty flag.
  - `text_extent(text, font_size)` and `font_scale(font_size)` expose layout metrics; `\n` starts a new line.
- Add the Text tool to `crates/crust-app`: a `Text` toolbar button and the `T` shortcut; a primary click on the canvas opens a positioned `Place Text` overlay (text field, `Font size` slider from `8` to `128` px in steps of `8`, `Place` and `Cancel` buttons) with a live preview and a dashed placement outline. `Enter` or `Place` commits one `History` snapshot in `primary_color`; `Escape` or `Cancel` discards the entry without touching the canvas.

Affected crates: `crust-core`, `crust-app`. No new Cargo dependencies, no C libraries, and no `deny.toml` license impact: the font is compiled-in data.

## Out of Scope

- TrueType/OpenType fonts, font families, bold/italic/underline, anti-aliasing, or text backgrounds (opaque/transparent modes).
- Editing, moving, or re-selecting text after it has been placed.
- Multi-line input in the overlay (the core API accepts `\n`, the overlay is a single-line field).
- Rendering non-ASCII glyphs (they draw as the fallback box).
