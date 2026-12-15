# Delta Specification: Canvas Core

## ADDED Requirements

### Requirement: Pure-Rust Bitmap Text Rasterization
`crust-core` SHALL provide `Tool::Text` and a built-in 5x8 bitmap font covering printable ASCII with a box fallback glyph, where `Canvas::draw_text` rasterizes text in one color at a font size clamped to `8..=128` px and rounded down to a multiple of `8`, clips to the canvas, treats `\n` as a line break, and returns whether any pixel was written, using no C library or new dependency.

#### Scenario: Glyphs rasterize as crisp scaled blocks
- GIVEN a white canvas and the text `"A"` at font sizes `8` and `16`
- WHEN `draw_text(origin, "A", Color::BLACK, size)` runs
- THEN each lit font pixel becomes a `scale x scale` black block at the origin (`scale = size / 8`), unlit pixels stay white, and the call returns `true` with `is_dirty()` set

#### Scenario: Font size normalization and text extents
- GIVEN font sizes below `8`, above `128`, or not a multiple of `8`, and empty, single-line, and multi-line strings
- WHEN `font_scale`, `normalize_font_size`, and `text_extent` are called
- THEN sizes clamp and round down to a multiple of `8`, an empty string measures `(0, 0)`, and extents grow by `6 * scale` per character and `10 * scale` per extra line

#### Scenario: Blank, unknown, and off-canvas text is safe
- GIVEN whitespace-only text, a non-ASCII character, or an origin at `i32::MIN` / `i32::MAX` or partly outside the canvas
- WHEN `draw_text` runs
- THEN whitespace writes nothing and returns `false` leaving the canvas clean, the unknown character draws the box glyph, and off-canvas glyph pixels are clipped without panicking in bounded time

### Requirement: Non-Mutating Text Preview
`Canvas` SHALL provide `copy_rgba_with_text_preview` writing the canvas pixels plus the rasterized text into a reusable output buffer, producing exactly the pixels `draw_text` would commit, without mutating the canvas pixels or `is_dirty()`.

#### Scenario: Text preview equals the committed raster
- GIVEN a clean canvas and a text, origin, color, and font size
- WHEN `copy_rgba_with_text_preview` fills a buffer and `draw_text` later runs on a clone with the same arguments
- THEN the buffer equals the clone's pixels while the original canvas pixels and `is_dirty()` remain unchanged
