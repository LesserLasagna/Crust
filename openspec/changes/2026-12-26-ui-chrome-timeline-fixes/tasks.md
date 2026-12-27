# Tasks: Fix UI Chrome, Palette Grid, Slider Rail, and Timeline Thumbnails (#208)

- [x] Add failing `egui_kittest` / unit tests in `crates/crust-app/src/app/tests/chrome.rs` and `crates/crust-app/src/app/timeline.rs` for 8×2 `PALETTE_16` bounds, slider rail contrast, `Timeline` chip selected state, `NEAREST` + checkerboard thumbnails, and `STROKE` section header.
- [x] Fix `palette_16` grid column width, stroke slider rail visuals, `compact_labeled_chip_button` `TileMode::Selected`, and `STROKE` header in `crates/crust-app/src/app/chrome.rs`.
- [x] Switch timeline thumbnail textures to `TextureOptions::NEAREST` and draw checkerboard backing in `crates/crust-app/src/app/timeline.rs`.
- [x] Update `openspec/specs/paint-ui/spec.md` (or sync on archive) and pass `scripts/check-spec-first cross-specs`, `scripts/in-container just gate`, and `scripts/build-wasm` + `scripts/test-deploy-web`.
