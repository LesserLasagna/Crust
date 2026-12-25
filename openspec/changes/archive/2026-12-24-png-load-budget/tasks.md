# Tasks

- [x] Update `openspec/specs/png-io/spec.md` with `MAX_PNG_FILE_BYTES` and `MAX_CANVAS_RGBA_BYTES` requirements and tri-surface parity notes.
- [x] Add `MAX_PNG_FILE_BYTES`, `MAX_CANVAS_RGBA_BYTES`, and bounded `read_file_limited` / `read_limited` helpers in `crates/crust-core/src/io.rs`.
- [x] Enforce `MAX_PNG_FILE_BYTES` in `Canvas::load_png` and `MAX_CANVAS_RGBA_BYTES` in `Canvas::from_png_bytes`.
- [x] Add unit and integration tests for valid loads, oversized files/streams, RGBA budget rejection, and error reporting.
- [x] Validate with `scripts/openspec validate --all --strict --no-interactive`, `scripts/check-spec-first cross-specs`, `scripts/check-spec-first pr-diff --base main --head HEAD`, and `scripts/in-container just gate`.
