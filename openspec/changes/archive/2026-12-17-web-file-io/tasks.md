# Tasks: WebAssembly Browser File I/O (#86)

- [x] Author OpenSpec updates in `openspec/specs/paint-ui/spec.md`, `openspec/specs/png-io/spec.md`, archive change `2026-12-17-web-file-io`, and `factory/work-items/WI-023-web-file-io.md`.
- [x] Implement pure-Rust cross-platform file-flow state machine (`WebFileIntent`, `PendingAction::OpenDropped`, byte Open/Save helpers, `ConfirmUnsaved` continuation) in `crates/crust-app/src/state.rs` and `crates/crust-app/src/state/persistence.rs`.
- [x] Implement `crates/crust-app/src/web_io.rs` (`wasm32` `inline_js` bridge for `showOpenFilePicker`, `<input type="file">`, `showSaveFilePicker`, `<a download>` Blob, and `beforeunload`), wire UI/shortcuts/drop in `app.rs`, `app/chrome.rs`, and `web/index.html`.
- [x] Add unit tests, verify `just build-wasm`, `just gate`, OpenSpec validation, and merge/close Issue `#86`.
