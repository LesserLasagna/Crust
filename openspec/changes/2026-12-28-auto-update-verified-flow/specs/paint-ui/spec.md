## ADDED Requirements

### Requirement: Help Auto-Update Toggle and Verified In-App Update Flow
`crust-app` SHALL persist `auto_update` (default `false`) in `UserPreferences` and expose `Help -> Auto-Update`, perform zero startup network requests when `false`, provide verified `Update Now` on desktop (`github.com/LesserLasagna/Crust/releases` HTTPS, `SHA256SUMS` check before extraction, read-only fallback, atomic replace with rollback), provide same-origin `/version.json` `Reload to Update` on `wasm32`, and guard restarts/reloads with `ConfirmUnsaved`.

#### Scenario: Auto-Update toggle persists with default false and performs zero startup calls
- GIVEN fresh `UserPreferences` on desktop or `wasm32`
- WHEN `Help -> Auto-Update` is inspected and toggled on or off
- THEN `auto_update` defaults to `false` (zero startup network calls), toggling persists `"updates": { "auto_update": true }` across JSON/`localStorage` round-trips, and invalid values fall back to `false`

#### Scenario: Desktop Update Now verifies SHA-256, handles read-only installs, and guards dirty restart
- GIVEN a newer desktop release on `github.com/LesserLasagna/Crust/releases`
- WHEN `Update Now` runs against a mismatched `SHA256SUMS`, a read-only install path, or a valid writable install with a dirty canvas
- THEN mismatched checksums fail before extraction, read-only/system paths report a clear package-manager/Releases fallback, and a valid replacement prompts `ConfirmUnsaved` before restarting

#### Scenario: WebAssembly checks same-origin version.json and guards Reload to Update
- GIVEN `crust-app` on `wasm32` with `connect-src 'self'`
- WHEN `Check for Updates...` compares same-origin `/version.json` against `running_version()` and the user clicks `Reload to Update` on a dirty canvas
- THEN zero third-party requests occur and `Reload to Update` opens `ConfirmUnsaved` before reloading the page
