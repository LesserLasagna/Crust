# Proposal: Adopt Dawn × Signalis Pixel-Terminal Design System (#209)

## Why

Issue #209 adopts the Dawn × Signalis (`v1.1`) tactile pixel-terminal visual language while keeping Nocturne Forge selectable:
1. Single hardcoded theme constants prevent switching between `Dawn × Signalis` (WCAG AA contrast-verified `v1.1` tokens, `0px` sharp pixel geometry, corner brackets) and `Nocturne Forge`.
2. Resting `4px`/`8px` rounded frames and plain 1-tone resize handles soften the pixel-art aesthetic and reduce handle contrast over mixed canvases.
3. Chrome icons rely on Unicode glyphs (`◆`, `✔`, `▾`, `▲`, `+`, `-`) and a `"Hack"` font fallback in `theme.rs` instead of crisp pixel-art bitmaps.
4. Top menu bar triggers carry resting borders and inline `(Ctrl+...)` text rather than quiet borderless triggers with right-aligned `STEEL` monospace shortcut hints.

## What Changes

- Add `UiTheme` (`DawnSignalis` default, `NocturneForge`) to `UserPreferences` with backward-compatible v1 JSON parsing (omitted `interface.theme` defaults to `DawnSignalis`), plus a live-previewing selector in `Settings -> Interface` (`Cancel`/`Escape` reverts, `Save` persists).
- Add `ThemePalette` (`dawn_signalis()`, `nocturne_forge()`, `palette_for`, `visuals_for`, `menu_style_for`, `apply_theme`, `active_palette`) while preserving existing `NocturneForge` constants and `forge_visuals()` helpers.
- Add `paint_corner_brackets` and `paint_square_handle` in `theme.rs`; draw L-reticle brackets when `use_corner_brackets` is true on active tool tiles, modals, and the canvas viewport frame; upgrade canvas and selection resize handles to `0px` 2-tone square handles.
- Add `paint_bitmap_with` (cell size + `'*'` accent token) and extend `ActionGlyph` with `7×7` chrome/action glyphs (`ZoomIn`, `ZoomOut`, `ZoomFit`, `PixelGrid`, `ChevronDown`, `ChevronUp`, `OmniBar`, `ResetColors`, `Plus`, `Minus`, `Clean`, `Modified`, and selection/transform glyphs). Replace Unicode chrome glyphs in `chrome.rs` and `timeline.rs` and remove the `"Hack"` font fallback in `theme.rs`.
- Render borderless transparent top menu triggers (`File`, `Edit`, `Image`, `View`, `Help`) highlighting with `surface_hover` + `accent_lavender` on hover/open, and render dropdown items via a shared helper with right-aligned `steel` monospace shortcut hints matching the Omni Bar.
- Evaluate SIL OFL font bundling (`Silkscreen`, `JetBrains Mono`, `IBM Plex Sans`) in `design.md` and defer binary font vendoring to a dedicated asset PR.

## Cross-Spec Impact

- `paint-ui`: adds dual-theme selection (`Dawn × Signalis` v1.1 default + `Nocturne Forge`), sharp `0px` geometry with corner brackets and 2-tone square handles, parameterized `7×7` chrome/action pixel glyph kit without `"Hack"` fallback, and quiet borderless menu triggers with right-aligned `STEEL` monospace shortcut hints.
- `canvas-core`, `crust-cli`, `crust-api`, `crust-mcp`: unaffected; all changes are confined to `crust-app` rendering and local UI preferences.
- `png-io`, `telemetry`, `release-observability`, `quality-gate`, `factory-pipeline`, `error-insight`, `alerting`, `product-analytics`, `code-review`: unaffected; pixel-art glyphs, themes, and menu layout do not alter PNG bytes, network/CSP rules, or telemetry payloads.

## Surface Parity

- Desktop GUI: applies dual-theme tokens, corner brackets, 2-tone square handles, `7×7` pixel glyphs, quiet menu triggers, right-aligned shortcut hints, and `Settings -> Interface` theme persistence (`$XDG_CONFIG_HOME/crust/preferences.json`).
- WebAssembly: shares the exact same `PaintApp`, `theme`, `pixel_icons`, and `UserPreferences` (`localStorage` `crust.preferences.v1`) code on `wasm32-unknown-unknown` with zero added font binaries or network fetches.
- CLI/OpenAPI/MCP: `gui-only:` visual theme, typography, pixel-art chrome glyphs, handle styling, and menu layout only affect `crust-app` rendering and local preferences; CLI/OpenAPI/MCP contracts are unaffected.
