# Design: WebAssembly Save `<a download>` Fallback

## Architecture & Flow (`crates/crust-app/src/web_io.rs`)

1. **JS Bridge (`save_via_picker_or_fallback`)**:
   - Attempt `window.showSaveFilePicker({ suggestedName, types: [{ accept: { "image/png": [".png"] } }] })`.
   - If the user cancels (`err.name === "AbortError"`), return cancelled (`WebIoEvent::SaveCancelled`) without downloading or mutating dirty state.
   - If `showSaveFilePicker` is unavailable or throws/rejects with any other error (e.g. `InvalidStateError` / `"File picker already active"`, `SecurityError` in cross-origin iframes, or `NotAllowedError`), automatically invoke `trigger_blob_download(suggested_name, bytes)` using `<a download="<normalized>.png">` + `URL.createObjectURL(new Blob([bytes], { type: "image/png" }))`, revoke the object URL cleanly, and report `WebIoEvent::Saved { filename }` (with `retained_handle = false`).
2. **State Update (`crates/crust-app/src/state/persistence.rs`)**:
   - `finish_external_save(filename)` clears `canvas.is_dirty()`, updates `active_path` (basename) and `status_message`, and runs any deferred `ConfirmUnsaved` action (`NewCanvas`, `OpenPath`, etc.).
3. **CLI / OpenAPI / MCP Parity**:
   - Verify `crust-cli canvas save` / `canvas png`, `POST /v1/canvas/save` / `GET /v1/canvas/png`, and `crust-mcp` `canvas_save` / `canvas_png` tests remain green.
