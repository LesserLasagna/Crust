# Delta Specification: Paint UI Help Menu (#88)

## MODIFIED Requirements

### Requirement: Classic Paint Layout and Crisp Pixel Viewport
`crust-app` SHALL present a top menu bar (`File`, `Edit`, `Image`, `View`, `Help`), left tool and color panel (`PALETTE_16`, FG/BG swatches, swap, RGB picker), bottom status bar, and central scrollable viewport with checkerboard backdrop and nearest-neighbor `0.25x` to `16x` zoom.

## ADDED Requirements

### Requirement: Help Menu, About Dialog, On-Demand Update Check, and Wiki Link
`crust-app` SHALL expose a `Help` menu (`About Crust`, `Check for Updates...`, `Wiki / Documentation`) showing build metadata and clickable links (`Repository`, `Releases`, `Wiki`), opening the Wiki in a new tab, and checking updates **only on explicit click** (desktop: non-blocking SemVer check on `releases/latest`; `wasm32`: zero network calls matching `connect-src 'self'`, reload notice + Releases link).

#### Scenario: Help About dialog displays metadata and opens external documentation links
- GIVEN `crust-app` on desktop or `wasm32`
- WHEN the user opens `Help -> About Crust`
- THEN `ActiveModal::About` displays running version (`CRUST_RELEASE_TAG` or `CARGO_PKG_VERSION`), target OS/arch metadata, `MIT` license, and clickable `Wiki`, `Releases`, and `Repository` links (`https://github.com/LesserLasagna/Crust/wiki`) launching via the desktop OS opener or browser tab, preserving unplaced text drafts and closing cleanly via `Close` or `Escape` without clobbering open document modals

#### Scenario: Help Wiki action opens the repository Wiki without leaving the canvas
- GIVEN `crust-app` with no blocking modal open
- WHEN the user selects `Help -> Wiki / Documentation`
- THEN `crust-app` opens `https://github.com/LesserLasagna/Crust/wiki` in a new browser tab without mutating canvas pixels or history

#### Scenario: Desktop update check runs only on explicit click and preserves zero startup calls
- GIVEN `PaintApp` constructed cleanly on desktop and then `Help -> Check for Updates...` explicitly invoked
- WHEN startup completes vs explicit update check receives a `releases/latest` JSON payload or transport error
- THEN zero network connections occur on startup, `Checking` transitions non-blockingly into `UpToDate`, `UpdateAvailable` (matching SemVer `major.minor.patch[-prerelease]`), or `Error` (never blocking canvas editing on cancel/close), and untrusted `html_url` values fall back to the canonical repository releases URL

#### Scenario: WebAssembly update check honors strict zero-network privacy
- GIVEN `crust-app` compiled for `wasm32-unknown-unknown`
- WHEN the user selects `Help -> Check for Updates...`
- THEN zero HTTP requests are initiated (`UpdateCheckState::WebManaged`), preserving `connect-src 'self'`, and the modal informs the user that `https://crust.lesserlasagna.com` updates automatically on reload with a link to GitHub Releases
