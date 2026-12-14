# WI-008: Unsaved Changes Confirmation and Native File Dialog Evaluation

- **Status**: `done`
- **GitHub Issue**: `#7` (`feat: add optional native OS file dialog and unsaved-changes confirmation`)
- **OpenSpec Change**: Archived at [`openspec/changes/archive/2026-12-14-unsaved-changes-and-dialog/`](../../openspec/changes/archive/2026-12-14-unsaved-changes-and-dialog/proposal.md); requirements synced into [`openspec/specs/paint-ui/spec.md`](../../openspec/specs/paint-ui/spec.md)
- **Area**: `crates/crust-app/`
- **Target Branch**: `feat/unsaved-changes-and-dialog`
- **Scorers**: `code-quality`: `approve` (`1.0`), `spec-conformance`: `approve` (`1.0`)

## Admission Prerequisite
Must pass the factory OpenSpec admission gate before entering `implement`:

```sh
scripts/factory-intake unsaved-changes-and-dialog
```

## Scope
Guard `New`, `Open`, and `Quit` (including window close requests) against accidental data loss when `canvas.is_dirty()` is `true` via an `Unsaved Changes` confirmation modal (`Save`, `Discard`, `Cancel`) in `crates/crust-app`, including seamless `Save -> Save As -> continue` chaining for untitled documents, and document the zero-dependency evaluation for native OS file dialogs.

## Acceptance Criteria
- [x] `scripts/factory-intake unsaved-changes-and-dialog` exits `0`.
- [x] `PaintAppState` unit tests cover `Save`, `Discard`, and `Cancel` for `New`, `Open`, and `Quit` (saved path and untitled `SaveAsPath` flow).
- [x] `crates/crust-app/tests/gui.rs` verifies headless `ConfirmUnsaved` interactions (`Cancel`, `Discard`, `Save -> SaveAsPath`).
- [x] `scripts/in-container --no-fetch just gate` passes cleanly (`fmt`, `clippy`, `repo-checks`, `nextest`, `deny`, `>= 90%` coverage).
- [x] OpenSpec change archived into `openspec/specs/paint-ui/spec.md` on handoff.
