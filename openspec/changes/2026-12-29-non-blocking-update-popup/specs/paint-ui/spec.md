## MODIFIED Requirements

### Requirement: Persistent User Preferences with Graceful Fallback
`crust-app` SHALL serialize `UserPreferences` (canvas/grid/brush/history/timeline/chrome defaults, opt-in `telemetry_opt_in` and `auto_update` defaulting to `false`, and optional sanitized `skipped_update_version`) to a local JSON file on desktop and `localStorage` (`crust.preferences.v1`) on `wasm32`, falling back gracefully on missing, unreadable, or corrupt data while honoring `CRUST_TELEMETRY` overrides.

#### Scenario: Preferences round-trip through JSON storage and survive corrupt files
- GIVEN a temporary preferences JSON path (desktop) or JSON payload (`wasm32`)
- WHEN customized preferences are saved and reloaded vs when the file is missing, not a regular file (directory or FIFO), malformed JSON, or contains out-of-range or negative values
- THEN valid saved preferences reload identically across sessions, while missing, non-regular, or malformed storage falls back cleanly to `UserPreferences::default()` without blocking startup, out-of-range integer fields (negative or beyond `u64`) clamp to safe bounds, whole-number floats such as `32.0` keep their value, fractional values keep the default, a number the JSON parser rejects (such as `1e400`) makes the whole file malformed, a file swapped for a FIFO after the regular-file check is rejected on the opened handle (without blocking on Linux, except MIPS and SPARC targets), all without panicking, and a non-UTF-8 config root environment value still selects its own preferences file

#### Scenario: Skipped update version omits when None and sanitizes invalid values
- GIVEN `UserPreferences` with `skipped_update_version` set to `None`, `"  v0.2.0  "`, a control-character string, an oversized string (`> 64` chars), or a non-string JSON value
- WHEN serialized with `to_json_string()` and reloaded with `from_json_str()`
- THEN `None` omits `"skipped_update_version"` from `"updates"` for backwards-compatible v1 JSON, `"  v0.2.0  "` trims and round-trips cleanly, and empty, control-character, oversized, or non-string values sanitize to `None`

#### Scenario: Desktop preferences are stored privately
- GIVEN a per-user `crust` configuration directory that already exists with group- or world-writable permissions on Unix
- WHEN preferences are saved to the default platform location
- THEN the preferences file is written atomically with `0600` permissions and its `crust` directory is restricted to `0700`, so other local users cannot replace the stored telemetry consent, while a `crust` directory that is a symbolic link keeps the permissions of its target

#### Scenario: An opt-out that failed to persist is not reverted by a later save
- GIVEN a desktop session whose telemetry opt-out was applied in memory but could not be written to the preferences file
- WHEN a later Settings save that edits only unrelated fields succeeds
- THEN the saved file carries the opt-out instead of the older stored consent, while a session with no unsaved opt-out (including one whose opt-in failed to persist) keeps adopting the latest stored consent written by another instance

#### Scenario: Privacy preference defaults off and honors CRUST_TELEMETRY overrides
- GIVEN `UserPreferences::default()` vs `telemetry_opt_in = true`
- WHEN `telemetry::Config::from_lookup_with_preference` evaluates desktop consent
- THEN default preferences keep telemetry strictly off, explicit `CRUST_TELEMETRY=0` disables telemetry even if `telemetry_opt_in` is `true`, explicit `CRUST_TELEMETRY=1` enables consent even if `telemetry_opt_in` is `false`, and `wasm32` remains strictly zero outbound telemetry

### Requirement: Application Settings Modal and Shortcut
`crust-app` SHALL expose `Settings...` (`Edit -> Settings...` and `Ctrl+,` / `ShortcutCommand::OpenSettings`, ignored behind open modals and text inputs) styled across the active theme with sections including **Canvas & Defaults**, **History**, **Interface**, **Accessibility**, and **Privacy & Telemetry** (including the shared `auto_update` toggle), validating numeric fields before saving and closing cleanly on `Cancel` or `Escape` without mutating active preferences.

#### Scenario: Ctrl+, and Edit menu open Settings and switch sections
- GIVEN `PaintApp` with no modal open
- WHEN `Ctrl+,` is pressed or `Edit -> Settings...` is clicked and the user switches between `Canvas & Defaults`, `History`, `Interface`, `Accessibility`, and `Privacy & Telemetry`
- THEN `ActiveModal::Settings` opens, displays the configured defaults and keyboard shortcuts overview, suppresses canvas shortcuts while open, preserves any deferred document action (`pending_after_save` / `pending_dropped_file`) on open and close (matching `OmniBar`; an unrelated background browser save keeps it open while a deferred continuation takes over on completion), and closes on `Escape` or `Cancel` without modifying active preferences

#### Scenario: Settings validation rejects out-of-range fields and Save applies valid changes
- GIVEN an open `ActiveModal::Settings` dialog
- WHEN invalid dimensions (`0`, `> 16384`, above the 64 MiB startup memory budget, or edited to exceed the renderer texture limit), brush size (`0` or `> 64`), pixel-grid threshold (`< 2.0` or `> 16.0`), or history limit (`0` or `> 512`) are submitted vs valid values
- THEN invalid inputs keep the modal open with an inline error and unchanged preferences, while valid inputs update live state (brush size, pixel-grid toggle/threshold, history capacity, compact chrome / shortcut-hints flags, `auto_update`, and defaults for `New Canvas`), persist preferences, and close the modal; stored default dimensions already above the renderer texture limit do not block saving unrelated settings until they are edited, and any popup left open behind a newly opened modal (color picker, menu) is closed

#### Scenario: Settings Privacy update notification toggle shares auto_update state
- GIVEN an open `Settings -> Privacy & Telemetry` tab
- WHEN the user toggles `"Notify when a new version is available"` and clicks `Save` vs `Cancel` (or another instance changed `auto_update` or `telemetry_opt_in` while the draft edited unrelated fields)
- THEN `Save` persists `UserPreferences.auto_update` as the single source of truth shared with `Help -> Auto-Update`, `Cancel` discards the edit, unrelated saves preserve concurrent `auto_update`, `skipped_update_version`, and revoked `telemetry_opt_in`, and privacy copy clarifies that desktop checks GitHub Releases only when opted in while `wasm32` checks same-origin `/version.json` only

## ADDED Requirements

### Requirement: Non-Blocking Update Available Popup and Version Suppression
`crust-app` SHALL notify users of unsuppressed newer releases via a non-blocking top-right popup (deferred during drags, hidden without discarding behind modals) without mutating `modal`, `text_entry`, `selection`, `canvas`, or `history`, supporting session-only dismissal (`Dismiss`) and persisted `SemVer`-aware skip suppression (`Skip this version`), while `wasm32` checks only same-origin `/version.json` (`300s` focus cooldown, `connect-src 'self'`).

#### Scenario: Update popup suppresses skipped and dismissed versions while notifying on newer SemVer
- GIVEN `PaintAppState` with `UpdateCheckState::UpdateAvailable` for `0.2.0`
- WHEN the user calls `show_update_popup_from_check`, then either `dismiss_update_popup` (`Dismiss`) or `skip_update_popup_version` (`Skip this version`)
- THEN `modal`, `text_entry`, `selection`, `canvas`, and `history` remain unchanged, `Dismiss` suppresses `0.2.0` only for the current session, `Skip this version` persists `skipped_update_version` without clobbering newer revoked `telemetry_opt_in` and suppresses `0.2.0`, `v0.2.0`, and older versions (`0.1.9`), while a newer release (`0.2.1`) notifies again

#### Scenario: Clearing skipped update version re-enables notification
- GIVEN `UserPreferences` with `skipped_update_version` set to `"0.2.0"`
- WHEN `clear_skipped_update_version` runs
- THEN `skipped_update_version` clears to `None` and persists cleanly without clobbering newer revoked `telemetry_opt_in` or `auto_update`, allowing `0.2.0` to trigger `show_update_popup_from_check` again
