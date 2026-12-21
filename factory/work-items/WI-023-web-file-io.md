# Work Item WI-023: Transpose File Open/Save/Save As to Browser WebAssembly (#86)

- **Issue:** #86 (`feat(web): transpose local file Open/Save/Save As flows to browser WebAssembly`)
- **Stage:** `done`
- **Owner:** LesserLasagna
- **Spec:** `openspec/changes/archive/2026-12-17-web-file-io/` -> `openspec/specs/paint-ui/spec.md`, `openspec/specs/png-io/spec.md`

## Acceptance Criteria

1. `File -> Open...`, `Save`, `Save As...`, `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S`, top-bar Save indicator, and PNG drag-and-drop work cleanly on `wasm32` using `showOpenFilePicker`/`<input type="file">` and `showSaveFilePicker` (retained handle) / `<a download>` Blob fallback.
2. `ConfirmUnsaved` (`Save` / `Discard` / `Cancel`), filename-only display, `beforeunload` dirty guard, and `crust-core` PNG error banners behave cleanly without OS path assumptions or server uploads.
3. Pure-Rust file-flow state machine unit tests, `just build-wasm`, OpenSpec validation, and `just gate` pass with `>= 90%` coverage.
