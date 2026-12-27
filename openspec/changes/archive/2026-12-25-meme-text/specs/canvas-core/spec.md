# Delta Specification: Canvas Core

## ADDED Requirements

### Requirement: Aligned and Outlined Multi-Line Text Rendering
`crust-core` SHALL provide `TextAlign` (`Left`, `Center`, `Right`), `TextStyle` (`color`, `font_size`, `align`, `outline_width` clamped to `0..=8`, `outline_color`), `Canvas::draw_text_styled`, and `Canvas::copy_rgba_with_text_preview_styled`, rendering glyph outlines before foreground fills, aligning multi-line text to the widest line, and keeping preview non-mutating and pixel-identical to commit.

#### Scenario: Multi-line alignment and outline render cleanly and preview matches commit
- GIVEN a canvas and multi-line text `"HI\nWORLD"` with `TextAlign::Center` (or `Right`), `outline_width: 2`, `outline_color: Color::BLACK`, and `color: Color::WHITE`
- WHEN `copy_rgba_with_text_preview_styled` and `draw_text_styled` run
- THEN the preview buffer equals the committed canvas pixels, `"HI"` is centered (or right-aligned) relative to `"WORLD"`, outline pixels surround glyph blocks in black, foreground pixels remain white, and preview leaves `is_dirty()` `false`
