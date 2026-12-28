## MODIFIED Requirements

### Requirement: Help Menu, About Dialog, On-Demand Update Check, and Wiki Link
`crust-app` SHALL expose a `Help` menu (`About Crust`, `Check for Updates...`, `Auto-Update`, `Wiki / Documentation`) showing build metadata and clickable links (`Repository`, `Releases`, `Wiki`), opening the Wiki in a new tab, and checking updates on explicit click or when `auto_update` is opted in (desktop: non-blocking SemVer check on `releases/latest`; `wasm32`: same-origin `/version.json` only, zero third-party requests).

#### Scenario: Help About dialog displays metadata and opens external documentation links
- GIVEN `crust-app` on desktop or `wasm32`
- WHEN the user opens `Help -> About Crust`
- THEN `ActiveModal::About` displays running version (`CRUST_RELEASE_TAG` or `CARGO_PKG_VERSION`), target OS/arch metadata, `MIT` license, and clickable `Wiki`, `Releases`, and `Repository` links (`https://github.com/LesserLasagna/Crust/wiki`) launching via the desktop OS opener or browser tab, preserving unplaced text drafts and any deferred document action (`pending_after_save` / `pending_dropped_file`) on open and close without clobbering open document modals (an unrelated background browser save keeps it open, while a deferred continuation takes over on completion)

#### Scenario: Help Wiki action opens the repository Wiki without leaving the canvas
- GIVEN `crust-app` with no blocking modal open
- WHEN the user selects `Help -> Wiki / Documentation`
- THEN `crust-app` opens `https://github.com/LesserLasagna/Crust/wiki` in a new browser tab without mutating canvas pixels or history

#### Scenario: Desktop update check runs only on explicit click unless Auto-Update is enabled
- GIVEN `PaintApp` constructed cleanly on desktop with `auto_update == false` (default)
- WHEN startup completes vs `Help -> Check for Updates...` receives a `releases/latest` JSON payload or transport error
- THEN zero network connections occur on startup, `Checking` transitions non-blockingly into `UpToDate`, `UpdateAvailable` (matching SemVer `major.minor.patch[-prerelease]`), or `Error` (never blocking canvas editing on cancel/close), and untrusted `html_url` values fall back to the canonical repository releases URL

#### Scenario: WebAssembly update check uses strictly same-origin version.json with zero third-party traffic
- GIVEN `crust-app` compiled for `wasm32-unknown-unknown`
- WHEN the user selects `Help -> Check for Updates...`
- THEN only a same-origin `/version.json` request (`mode: "same-origin"`, `redirect: "error"`, `connect-src 'self'`, zero third-party requests) is issued, preserving any deferred document action (`pending_after_save` / `pending_dropped_file`) on open and close, and transitioning to `UpdateAvailable` (`Reload to Update`) or `WebManaged`

## ADDED Requirements

### Requirement: Help Auto-Update Toggle and Verified In-App Update Flow
`crust-app` SHALL persist `auto_update` (default `false`) in `UserPreferences` and expose `Help -> Auto-Update`, perform zero startup network requests when `false`, provide verified `Update Now` on desktop (`github.com/LesserLasagna/Crust/releases` HTTPS-only, `SHA256SUMS` check before extraction, read-only fallback, atomic replace), provide same-origin `/version.json` `Reload to Update` on `wasm32`, and guard restarts/reloads with `ConfirmUnsaved`.

#### Scenario: Auto-Update toggle persists with default false and controls startup checks
- GIVEN fresh `UserPreferences` on desktop or `wasm32`
- WHEN `Help -> Auto-Update` is inspected and toggled on or off
- THEN `auto_update` defaults to `false` (zero startup network calls), toggling persists `"updates": { "auto_update": true }` across JSON/`localStorage` round-trips without clobbering revoked telemetry consent, and invalid values fall back to `false`

#### Scenario: Desktop Update Now verifies SHA-256, handles read-only installs, and guards dirty restart
- GIVEN a newer desktop release on `github.com/LesserLasagna/Crust/releases`
- WHEN `Update Now` runs against a mismatched `SHA256SUMS`, a read-only/shared-sticky install path, or a valid writable install with a dirty canvas or unplaced text draft
- THEN mismatched checksums fail before extraction, read-only/system/sticky paths report a clear fallback, and a valid replacement prompts `ConfirmUnsaved` before restarting (preserving drafts if canceled)

#### Scenario: WebAssembly checks same-origin version.json and guards Reload to Update
- GIVEN `crust-app` on `wasm32` with `connect-src 'self'`
- WHEN `Check for Updates...` compares same-origin `/version.json` against `running_version()` and the user clicks `Reload to Update` on a dirty canvas or unplaced text draft
- THEN zero third-party requests or cross-origin redirects occur and `Reload to Update` opens `ConfirmUnsaved` before reloading the page without a duplicate `beforeunload` prompt
