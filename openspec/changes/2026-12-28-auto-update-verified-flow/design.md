# Design: Auto-Update Option and Verified In-App Update Flow (#223)

## Technical Decisions

1. **Preference Persistence (`preferences.rs`)**: `UserPreferences` adds `auto_update: bool` (default `false`), serialized in `"updates": { "auto_update": <bool> }`. Malformed or missing fields fall back gracefully to `false` so desktop startup performs zero network requests by default.
2. **Pure-Rust SHA-256 & Bounded Downloads (`updates.rs`)**: Desktop self-update downloads `SHA256SUMS` (<= 64 KiB) and the platform release archive (<= 64 MiB) strictly over HTTPS from `https://github.com/LesserLasagna/Crust/releases/...` with bounded request timeouts, computing SHA-256 in pure Rust before extraction.
3. **Safe Extraction & Atomic Replacement (`updates.rs`)**: Before downloading, `check_install_writable` detects read-only or package-manager paths (`/usr/bin`, `/usr/local/bin`, `/bin`, `/sbin`, `/opt`, `/snap`, `/nix/store`, or non-writable parent dir) and returns a clear fallback message. Archive entries are validated against traversal/symlinks/size budgets before extraction into a staging dir next to the binary, followed by atomic rename with `.bak` rollback on failure.
4. **Unsaved Guard (`state/persistence.rs`)**: `PendingAction::RestartForUpdate` and `PendingAction::ReloadForUpdate` route through `request_guarded_action` so dirty canvases prompt `ConfirmUnsaved` (Save / Discard / Cancel) before relaunching or reloading.
5. **WebAssembly Same-Origin Check (`web.rs`, `help.rs`)**: Browser builds fetch only same-origin `/version.json` (`connect-src 'self'`), compare against `running_version()` via `SemVer`, and offer `Reload to Update` guarded by `ConfirmUnsaved`.
