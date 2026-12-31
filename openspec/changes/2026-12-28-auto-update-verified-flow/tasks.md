# Tasks: Auto-Update Option and Verified In-App Update Flow (#223)

- [x] Add failing unit and `egui_kittest` tests in `crates/crust-app/src/preferences.rs`, `crates/crust-app/src/updates.rs`, `crates/crust-app/src/state/tests/mod.rs`, and `crates/crust-app/src/app/tests/chrome.rs` for `auto_update` persistence, SHA-256 verification/rejection, read-only install fallback, atomic replace/rollback, `ConfirmUnsaved` restart/reload guard, and `Help` menu UI.
- [x] Add `auto_update: bool` (default `false`) to `UserPreferences` in `crates/crust-app/src/preferences.rs`.
- [x] Implement pure-Rust SHA-256 verification, bounded download/extraction, read-only install detection, and atomic binary replacement with rollback in `crates/crust-app/src/updates.rs`.
- [x] Add `PendingAction::RestartForUpdate` and `PendingAction::ReloadForUpdate` through `ConfirmUnsaved` in `crates/crust-app/src/state.rs` and `crates/crust-app/src/state/persistence.rs`.
- [x] Wire `Help -> Auto-Update`, desktop `Update Now`, and `wasm32` same-origin `/version.json` `Reload to Update` in `crates/crust-app/src/app/help.rs`, `crates/crust-app/src/app.rs`, and `crates/crust-app/src/web.rs`.
- [x] Pass `scripts/check-spec-first cross-specs`, `scripts/in-container just gate`, and `scripts/in-container scripts/build-wasm` + `scripts/test-deploy-web`.
