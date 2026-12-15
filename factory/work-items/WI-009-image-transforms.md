# WI-009: Image Transformations (Rotate 90/180, Flip H/V, Invert Colors)

- **Status**: `done`
- **GitHub Issue**: `#2` (`feat: add image transformations (rotate 90/180, flip H/V, invert colors)`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-15-image-transforms/`](../../openspec/changes/archive/2026-12-15-image-transforms/proposal.md); requirements synced into [`openspec/specs/canvas-core/spec.md`](../../openspec/specs/canvas-core/spec.md) and [`openspec/specs/paint-ui/spec.md`](../../openspec/specs/paint-ui/spec.md)
- **Area**: `crates/crust-core/`, `crates/crust-app/`
- **Target Branch**: `feat/image-transforms`
- **Scorers**: `code-quality`: `approve` (`1.0`), `spec-conformance`: `approve` (`1.0`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake image-transforms
```

## Scope
Implement pure-Rust `Rotate 90° CW`, `Rotate 90° CCW`, `Rotate 180°`, `Flip Horizontal`, `Flip Vertical`, and `Invert Colors` (preserving alpha) in `crust-core`, and expose them in `crust-app`'s `Image` menu operating on the active rectangular selection when present or on the whole canvas with `History` undo/redo support.

## Acceptance Criteria
- [x] `scripts/factory-intake image-transforms` exits `0`.
- [x] Pure-Rust unit tests cover odd/even rectangular canvases, `1x1` edge cases, alpha preservation on invert, and `SelectionBuffer` transforms.
- [x] `PaintAppState` and `tests/gui.rs` cover `Image` menu dispatch, undo/redo restoring pixels and dimensions, and selection-scoped transforms.
- [x] `scripts/in-container --no-fetch just gate` passes cleanly (`fmt`, `clippy`, `repo-checks`, `nextest`, `deny`, `>= 90%` coverage).
- [x] OpenSpec change archived into `openspec/specs/{canvas-core,paint-ui}/spec.md` on handoff.
