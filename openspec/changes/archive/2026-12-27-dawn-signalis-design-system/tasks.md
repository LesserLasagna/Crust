# Tasks: Dawn × Signalis Pixel-Terminal Design System (#209)

- [x] Author OpenSpec proposal, design (including SIL OFL font evaluation), tasks, and `paint-ui` delta spec.
- [x] Add `UiTheme` (`DawnSignalis` default, `NocturneForge`) with backward-compatible JSON persistence in `preferences.rs` and selector in `Settings -> Interface` with live preview.
- [x] Add `ThemePalette`, `apply_theme`, `active_palette`, `paint_corner_brackets`, `paint_window_brackets`, and `paint_square_handle` in `theme.rs`; remove `"Hack"` font fallback.
- [x] Parameterize `paint_bitmap_with` and add `7×7` `ActionGlyph` bitmaps in `app/pixel_icons.rs` with distinctness and non-emptiness unit tests.
- [x] Wire active palette, corner brackets, 2-tone square handles, pixel glyphs, quiet borderless menu triggers, and shared right-aligned `STEEL` shortcut menu helper across `app.rs`, `chrome.rs`, `timeline.rs`, `viewport.rs`, `resize_handles.rs`, `selection_handles.rs`, `settings.rs`, `help.rs`, `omni_bar.rs`, `text_overlay.rs`, and `pixel_grid.rs`.
- [x] Update affected unit tests and add targeted theme/glyph/bracket/menu tests.
- [x] Verify `just gate`, `cargo test -p crust-app --test gui --locked`, `scripts/build-wasm`, `scripts/test-deploy-web`, and OpenSpec checks.
- [x] Update Auto-Wiki `User-Guide.md` generation in `scripts/build-wiki` to document `Settings -> Interface` theme selection (`Dawn × Signalis` / `Nocturne Forge`, live preview, `Save`, `Cancel`, `Escape`) and verify `scripts/build-wiki` + `scripts/test-build-wiki`.
