# Design: Non-Blocking Update Available Popup (#206)

## Technical Decisions

1. **Persisted Skip Version (`preferences.rs`)**:
   - Add `pub skipped_update_version: Option<String>` (default `None`) to `UserPreferences`, serialized under `"updates"` only when `Some` so default v1 JSON remains backwards-compatible.
   - `sanitize_skipped_update_version` trims whitespace, rejects control characters and strings longer than 64 characters, and normalizes empty strings to `None`.
   - Parsing falls back cleanly to `None` on missing, `null`, non-string, or invalid values across both desktop JSON and `wasm32` `localStorage` (`crust.preferences.v1`).

2. **SemVer-Aware Suppression (`state/updates.rs`)**:
   - Reuse `updates::SemVer::parse` (`pub(crate)` in `crates/crust-app/src/updates.rs`).
   - `versions_match_for_suppression(candidate, suppressed)` parses both inputs as `SemVer` and returns `candidate <= suppressed` so skipping `0.2.0` suppresses `0.2.0`, `v0.2.0`, and older downgrades (`0.1.9`, `0.2.0-rc.1`) while a newer release (`0.2.1`, `0.3.0`) notifies again. Non-`SemVer` values fall back to trimmed non-empty exact equality.
   - `PaintAppState` holds `pub(crate) update_popup: Option<UpdateNotification>` and private session-only `dismissed_update_version: Option<String>`.
   - `show_update_popup_from_check()` reads `self.update_check` and populates `update_popup` only for an unsuppressed `UpdateAvailable`, never mutating `modal`, `text_entry`, `selection`, `canvas`, or `history`.
   - `dismiss_update_popup()` records `dismissed_update_version` for the current session only and clears `update_popup`.
   - `skip_update_popup_version()` and `clear_skipped_update_version()` persist `preferences.skipped_update_version` while reloading the latest persisted `telemetry_opt_in` (unless `telemetry_opt_out_unsaved` is set) and `auto_update` so concurrent instances cannot clobber revoked consent or unrelated update toggles.

3. **Shared Auto-Update Preference in Settings (`state/settings.rs`, `app/settings.rs`)**:
   - `SettingsDraft` carries `auto_update: bool` and `initial_auto_update: bool`, sharing `UserPreferences.auto_update` as the single source of truth with `Help -> Auto-Update` (default `false`).
   - `Settings -> Privacy & Telemetry` renders `"Notify when a new version is available"` with explicit notes that desktop checks GitHub Releases only when opted in (default off) and `wasm32` checks same-origin `/version.json` only (zero third-party requests, zero cookies).
   - `confirm_settings()` preserves newer persisted `telemetry_opt_in`, `auto_update` (when unchanged in the draft), and `skipped_update_version`.

4. **Same-Origin `wasm32` Trigger Policy (Milestone 2)**:
   - On `wasm32`, `/version.json` is fetched strictly same-origin (`connect-src 'self'`, zero third-party requests, zero cookies) on startup and on focus return gated by a bounded `300s` cooldown.
   - On desktop, zero startup network calls occur when `auto_update` is `false`.

5. **Non-Blocking Popup Placement & Accessibility (Milestone 2)**:
   - Render `UpdateNotification` as a non-blocking `egui::Area` anchored top-right below top chrome (`menu_bar` and `SlimRailTopStrip` when active) instead of opening `ActiveModal::CheckUpdates`, keeping the canvas interactive and shortcuts active.
   - Defer presentation while a pointer drag (`drag`, `resize_drag`, `selection_resize_drag`) is active; hide without discarding state while a modal (`modal != ActiveModal::None`) is open so it reappears when the modal closes, and preserve any unplaced `text_entry`.
   - Provide **View Release** (desktop) / **Reload to Update** (`wasm32`, routed through `ConfirmUnsaved`) and **Releases**, **Skip this version**, and **Dismiss**, using active theme palette tokens across all four themes (`DawnSignalis`, `NocturneForge`, `A11yDark`, `A11yLight`) with WCAG contrast, `>= 28×28` pt targets under `large_targets`, and keyboard accessibility.
