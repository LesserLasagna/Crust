# Tasks: Text Tool

- [x] Add `Tool::Text` and update every exhaustive `Tool` match in `crust-core` (`tools.rs`, `constrain.rs`).
- [x] Implement `crates/crust-core/src/text.rs` (bitmap font table, `font_scale`, `normalize_font_size`, `text_extent`, `Canvas::draw_text`, `Canvas::copy_rgba_with_text_preview`) and re-export it from `lib.rs`.
- [x] Add core unit tests for font-size clamping, extents, exact glyph pixels at several scales, descenders, fallback glyph, whitespace/empty text, clipping, extreme origins, and non-mutating preview.
- [x] Add `TextEntry`, `text_entry`, `font_size`, and the text lifecycle methods in `crates/crust-app/src/state/text.rs`; route `display_rgba`, `begin_stroke`, `set_tool`, `save`, `cancel_stroke`, `handle_shortcut`, and `status_bar_summary` through them.
- [x] Add the `Text` toolbar button, the `T` shortcut, the `Place Text` overlay with `Font size` control, and the dashed placement outline in `crates/crust-app/src/app.rs` and `crates/crust-app/src/app/text_overlay.rs`.
- [x] Add state tests and headless GUI tests for placement, preview, commit with one undo snapshot, `Escape` cancel, and the `T` shortcut.
- [x] Update `README.md` and `docs/qa.md` with the Text tool and its shortcut.
- [x] Verify `scripts/in-container just gate` passes and `scripts/openspec validate --all --strict --no-interactive` exits `0`, with every `.rs` file <= 1500 lines.
