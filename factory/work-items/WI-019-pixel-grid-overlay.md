# WI-019: Pixel Grid Overlay at High Zoom

- **Status**: `in-progress`
- **GitHub Issue**: `#4` (`feat: add pixel grid overlay at high zoom (>= 400%)`)
- **OpenSpec Change**: [`openspec/changes/pixel-grid-overlay/`](../../openspec/changes/pixel-grid-overlay/proposal.md)
- **Area**: `crates/crust-app/`
- **Target Branch**: `feat/issue-4-pixel-grid-overlay`
- **Scorers**: pending

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake pixel-grid-overlay
```

## Scope
Add a `show_pixel_grid` toggle to `PaintAppState`, bound to `Ctrl+G` and `View -> Pixel Grid`. While it is on and zoom is `>= 4.0` (`400%`), draw crisp 1-physical-pixel lines between canvas pixels in the viewport. The grid is a screen overlay only and never reaches `Canvas` pixels or saved PNG files.

## Acceptance Criteria
- [ ] `scripts/factory-intake pixel-grid-overlay` exits `0`.
- [ ] `show_pixel_grid` defaults to `false` and toggles through `Ctrl+G` and `View -> Pixel Grid (Ctrl+G)`; `Ctrl+G` is ignored while a modal is open.
- [ ] The grid is visible only when enabled and zoom is `>= 4.0`, with tests at `2.0`, just below `4.0`, `4.0`, `8.0`, and `16.0`.
- [ ] Tests show toggling and rendering leave canvas bytes, `display_rgba()`, history, the dirty flag, and saved PNG pixels unchanged.
- [ ] `scripts/in-container just gate` passes cleanly (`fmt`, `clippy`, `repo-checks`, `nextest`, `deny`, `>= 90%` coverage).
- [ ] OpenSpec change archived into `openspec/specs/paint-ui/spec.md` on handoff.
