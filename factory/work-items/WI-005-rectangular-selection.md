# WI-005: Rectangular Selection (Move, Cut, Copy, Paste, Delete, Crop)

- **Status**: `done`
- **OpenSpec Change**: Archived at `openspec/changes/archive/2026-12-14-rectangular-selection/`; requirements synced into `openspec/specs/`
- **Crates**: `crust-core`, `crust-app`
- **Branch / Commit**: `feat/rectangular-selection` (`eee71d0`, fast-forwarded to `main`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake rectangular-selection
```

## Scope
Add classic MS Paint rectangular selection to Crust:
- `Tool::Select` (`S`) with drag-to-select and contrasting dashed overlay.
- Floating selection move (drag inside selection lifts pixels, fills origin with
  `secondary_color`, previews live, commits on deselect/`Enter`, cancels on `Escape`).
- `Edit` actions & shortcuts: `Cut` (`Ctrl+X`), `Copy` (`Ctrl+C`),
  `Paste` (`Ctrl+V`), `Delete` (`Delete`/`Backspace`), `Crop to Selection`.

## Acceptance Criteria
- [x] `scripts/factory-intake rectangular-selection` exits `0`.
- [x] All requirements and scenarios in `openspec/changes/archive/2026-12-14-rectangular-selection/specs/` are implemented and unit-tested.
- [x] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [x] OpenSpec change archived into `openspec/specs/` on handoff.
