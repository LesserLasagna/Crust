# WI-010: Shift Constraints for Shapes (Square, Circle, 45-Degree Lines)

- **Status**: `in-progress`
- **GitHub Issue**: `#3` (`feat: add Shift constraints for shapes (square, circle, 45-degree lines)`)
- **OpenSpec Change**: [`openspec/changes/shift-shape-constraints/`](../../openspec/changes/shift-shape-constraints/proposal.md)
- **Area**: `crates/crust-core/`, `crates/crust-app/`
- **Target Branch**: `feat/issue-3-shift-shape-constraints`
- **Scorers**: pending

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake shift-shape-constraints
```

## Scope
While `Shift` is held, constrain `Rect` and `Ellipse` drags to equal absolute spans (square, circle) and snap `Line` drags to the nearest 45-degree increment, identically in the live preview and the committed shape. Coordinate math lives in `crust-core`; `crust-app` tracks the modifier.

## Acceptance Criteria
- [x] `scripts/factory-intake shift-shape-constraints` exits `0`.
- [x] Pure-Rust unit tests cover squares in every drag quadrant, zero-delta and zero-length drags, 45-degree snapping in all eight directions and near boundaries, non-shape passthrough, and `i32` saturation.
- [x] `PaintAppState` tests show identical preview and commit for `Rect`, `Ellipse`, and `Line` with `Shift`, unconstrained drags without it, and mid-drag toggling; a headless viewport drag holding `Shift` commits a square.
- [x] `scripts/in-container just gate` passes cleanly (`fmt`, `clippy`, `repo-checks`, `nextest`, `deny`, `>= 90%` coverage).
- [ ] OpenSpec change archived into `openspec/specs/{canvas-core,paint-ui}/spec.md` on handoff.
