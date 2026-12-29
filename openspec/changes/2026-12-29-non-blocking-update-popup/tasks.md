# Tasks: Non-Blocking Update Available Popup (#206)

- [x] Author OpenSpec change (`proposal.md`, `design.md`, `tasks.md`, `specs/paint-ui/spec.md`) and document `gui-only:` Core+CLI exception (CLI/OpenAPI/MCP update checks stay strictly on-demand).
- [x] Add `skipped_update_version` persistence and sanitization in `crates/crust-app/src/preferences.rs` with unit tests.
- [x] Add `crates/crust-app/src/state/updates.rs` with `UpdateNotification`, `versions_match_for_suppression`, and `PaintAppState` popup methods; wire minimally in `crates/crust-app/src/state.rs`.
- [x] Add `SettingsDraft.auto_update` and `Settings -> Privacy & Telemetry` `"Notify when a new version is available"` checkbox with cross-instance preservation and unit tests.
- [x] Milestone 2 (Desktop TDD): render non-blocking top-right `egui::Area` popup deferred during drags/modals with actions and theme coverage across all 4 themes (`app/update_popup.rs`, `tests/gui_updates.rs`).
- [x] Milestone 2 (WebAssembly): wire same-origin `/version.json` startup + `300s` focus-return cooldown check and validate `scripts/build-wasm` and `scripts/test-deploy-web`.
- [x] E2E & Gate: run `scripts/openspec validate --all --strict --no-interactive`, `scripts/check-spec-first cross-specs`, and `scripts/in-container just gate`.
- [ ] Native desktop QA: unverified (headless container without display server; covered by `egui_kittest` headless tests and `PaintAppState` unit tests).
- [x] Docs & Auto-Wiki: update `README.md`, `scripts/build-wiki`, and `scripts/test-build-wiki`, and verify `scripts/build-wiki` / `scripts/test-build-wiki`.
