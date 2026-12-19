# Delta Specification: Paint UI

## ADDED Requirements

### Requirement: WebAssembly Browser File Open, Save, and Drag-and-Drop
`crust-app` on `wasm32` SHALL support PNG Open (`Ctrl+O` / `File -> Open`), PNG canvas drag-and-drop, Save (`Ctrl+S` / `File -> Save` / Save icon), and Save As (`Ctrl+Shift+S`) via browser pickers/downloads (`showOpenFilePicker`/`<input type="file">`, retained-handle `showSaveFilePicker`/`<a download>` Blob fallback), preserving `ConfirmUnsaved`, filename-only display, `Canvas::from_png_bytes`, and `beforeunload` dirty guarding.

#### Scenario: Browser Open and drag-and-drop decode PNG bytes identically to desktop
- GIVEN an encoded PNG selected via browser file picker or dropped onto the canvas viewport
- WHEN valid or invalid PNG bytes arrive in `PaintAppState`
- THEN valid bytes decode via `Canvas::from_png_bytes`, clear history and dirty state, and display the basename filename, while invalid PNG bytes preserve the existing canvas and surface the decode error message without leaking OS paths

#### Scenario: Browser Save retains handle on File System Access and falls back to filename-normalized download
- GIVEN a canvas edited on `wasm32`
- WHEN `Save` or `Save As` runs with File System Access support vs download fallback
- THEN File System Access retains the chosen handle so subsequent `Save` writes in place and `Save As` opens a new picker, while download fallback normalizes `.png` filenames (prompting only when untitled on Save or on Save As), clears dirty state via `finish_external_save`, preserves `ConfirmUnsaved` (`Save` / `Discard` / `Cancel`) deferred continuation, and arms `beforeunload` only while `canvas.is_dirty()` is true
