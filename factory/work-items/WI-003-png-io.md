# WI-003: Pure-Rust PNG Load and Save

- **Status**: `done`
- **Crates**: `crust-core`
- **Branch / Commit**: `feat/png-io` (`54d6043`, fast-forwarded to `main`)

## Scope
Add fast, pure-Rust PNG encoding and decoding to `crust-core` using the `png`
crate (MIT / Apache-2.0 compatible with `deny.toml`).

## Requirements
1. `IoError` enum (using clean `std::fmt::Display` + `std::error::Error`, no heavy
   extra crates needed unless already clean in `deny.toml`) covering I/O errors,
   PNG decode/encode errors, unsupported/empty dimensions, and invalid buffer sizes.
2. `Canvas::to_png_bytes(&self) -> Result<Vec<u8>, IoError>` and
   `Canvas::save_png(&self, path: impl AsRef<Path>) -> Result<(), IoError>`.
3. `Canvas::from_png_bytes(bytes: &[u8]) -> Result<Canvas, IoError>` and
   `Canvas::load_png(path: impl AsRef<Path>) -> Result<Canvas, IoError>`.
4. Decode normalizes RGB, Grayscale, Grayscale+Alpha, Indexed/Palette, and RGBA
   8-bit PNG images into Crust's RGBA8 pixel layout cleanly (`png::Transformations::EXPAND | STRIP_16`
   or explicit color-type handling).
5. `deny.toml` updated only if a transitive permissive license (e.g. `Zlib` for
   `miniz_oxide` or deflate compression crates) is genuinely required by `png` and documented.

## Acceptance Criteria
- [x] Round-trip encode/decode preserves exact RGBA pixels and dimensions.
- [x] RGB8, Grayscale8, RGBA8, and corrupt/empty PNG inputs are tested.
- [x] `cargo deny --offline check bans licenses sources` and `just gate` pass.
