# WI-011: Text Tool

- **Status**: `in-progress`
- **GitHub Issue**: `#1` (`feat: add Text tool for placing text on canvas`)
- **OpenSpec Change**: [`openspec/changes/text-tool/`](../../openspec/changes/text-tool/proposal.md)
- **Area**: `crates/crust-core/`, `crates/crust-app/`
- **Target Branch**: `feat/issue-1-text-tool`
- **Scorers**: pending

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake text-tool
```

## Scope
Add the classic Paint Text tool: `Tool::Text` with the `T` shortcut, a positioned `Place Text` overlay with a font size control and live preview, and pure-Rust bitmap glyph rasterization in `crust-core` that commits in `primary_color` as one undoable `History` snapshot. `Escape` cancels without mutating the canvas. The font is compiled-in data, so no Cargo dependency or C library is added.

## Acceptance Criteria
- [ ] `scripts/factory-intake text-tool` exits `0`.
- [ ] Pure-Rust unit tests cover font-size clamping, text extents, exact glyph pixels at several scales, descenders, the fallback glyph, blank text, clipping, extreme origins, and the non-mutating preview.
- [ ] `PaintAppState` tests cover placement, preview equals commit, one undo snapshot per commit, `Escape` cancel, empty confirm, and commit/discard on tool switch, save, and undo.
- [ ] Headless GUI tests cover the `T` shortcut, the `Place Text` overlay with `Font size`, `Enter` commit, and `Escape` cancel.
- [ ] `scripts/in-container just gate` passes cleanly (`fmt`, `clippy`, `repo-checks`, `nextest`, `deny`, `>= 90%` coverage).
- [ ] OpenSpec change archived into `openspec/specs/{canvas-core,paint-ui}/spec.md` on handoff.
