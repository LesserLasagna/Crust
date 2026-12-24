# Tasks: Bound Flood-Fill Seed Stack and Validate GPU Texture Bounds (#171)

- [x] Author OpenSpec change `2026-12-24-flood-fill-texture-bounds` and update `openspec/specs/canvas-core/spec.md` and `openspec/specs/paint-ui/spec.md`.
- [x] Replace raw `flood_fill` seed `Vec` in `crates/crust-core/src/tools.rs` with bounded `SeedQueue` and lazy deduplicating `SeedBitset`.
- [x] Guard `PaintApp::sync_texture` in `crates/crust-app/src/app.rs` against oversized dimensions (`max_texture_side`, `MAX_PNG_DIMENSION`) and mismatched RGBA byte length, rendering a clean non-panicking viewport notice on failure.
- [x] Add unit tests for pathological flood-fill patterns and oversized texture upload guards.
- [x] Verify OpenSpec validation, `scripts/check-spec-first cross-specs`, `scripts/check-spec-first pr-diff --base main --head HEAD`, and `GATE_SNAPSHOT=1 RDC_TARGET_VOLUME=crust-swarm-bounds scripts/in-container just gate`.
