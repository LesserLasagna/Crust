# WI-005: Rectangular Selection (Move, Cut, Copy, Paste, Delete, Crop)

- **Status**: `ready`
- **OpenSpec Change**: [`openspec/changes/rectangular-selection/`](../../openspec/changes/rectangular-selection/proposal.md)
- **Crates**: `crust-core`, `crust-app`
- **Target Branch**: `feat/rectangular-selection`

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
- [ ] `scripts/factory-intake rectangular-selection` exits `0`.
- [ ] All requirements and scenarios in `openspec/changes/rectangular-selection/specs/` are implemented and unit-tested.
- [ ] `scripts/in-container just gate` passes cleanly (`>= 90%` coverage).
- [ ] OpenSpec change archived into `openspec/specs/` on handoff.
