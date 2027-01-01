# Proposal: WCAG AAA Accessibility Mode (`#211`)

## Why

Crust's default `Dawn × Signalis` and legacy `Nocturne Forge` themes target WCAG AA dark aesthetics with `18×18` pt palette swatches, `14` pt pip rails, `9.5–11.5` pt monospace chrome labels, and `1px` focus strokes. Users who need higher contrast, light polarity, larger hit targets, readable proportional sans typography, stronger focus indicators, or reduced flash overlays need a first-class, persisted, offline WCAG AAA Accessibility Mode without disturbing default `Dawn × Signalis` or `Nocturne Forge` behavior.

## What Changes

- Add `UiTheme::A11yDark` (`"a11y_dark"`, `"A11y Dark (AAA)"`) and `UiTheme::A11yLight` (`"a11y_light"`, `"A11y Light (AAA)"`) to `UserPreferences` with exact Figma Page `08` WCAG 2.1 AAA token matrices (`dark_mode: false` on `A11yLight`, `radius_frame: 0`, `radius_modal: 0`, `use_corner_brackets: false`).
- Add a dedicated `ThemePalette.text_inverse` token replacing overloaded `palette.viewport` on accent fills across `app.rs`, `chrome.rs`, and `tool_options.rs`.
- Add `AccessibilityConfig` and persisted `"accessibility"` v1 JSON fields (`accessible_ui_mode`, `readable_sans_font`, `large_targets`, `strong_focus_and_reduced_flash`, all defaulting to `false` when omitted).
- Add a fifth `SettingsSection::Accessibility` tab (`Settings -> Accessibility`) with a master `Accessible UI mode (WCAG AAA high contrast)` toggle (coupling the 3 granular flags and switching between non-A11y and `A11yDark`/`DawnSignalis`), quick `A11y Dark (AAA)` / `A11y Light (AAA)` polarity selector, 3 granular checkboxes, live preview via `AppliedVisualState`, `Cancel`/`Escape` revert, and `Save` persistence.
- Enforce offline readable sans typography (`FontFamily::Proportional` using `epaint`'s bundled `Ubuntu-Light` with a strict `>= 12.0` pt floor across all `TextStyle`s and chrome labels via `theme::chrome_font_id`) when `readable_sans` is enabled (vendored `IBM Plex Sans` TTF assets remain deferred to the dedicated SIL OFL font-asset PR noted in `#209/design.md`).
- Scale interactive controls to `>= 28×28` pt when `large_targets` is enabled (zoom `+`/`-`/`100%`, save button, undo/redo, timeline chip, brush `-`/`+`/pip gauge/dot cards/Outline-Filled/Text presets, menu items/triggers, and `PALETTE_16` swatches arranged in a `4×4` grid inside the `176.0` pt sidebar and `28×28` in `SlimRailTopStrip`).
- Paint static `2.0`-pt outer focus rings (`palette.spark`, `StrokeKind::Outside`) via `theme::paint_focus_ring`, disable `text_cursor.blink`, and suppress `history_flash` (including live preview from Settings) under `strong_focus_rings` / `reduced_flash`.
- Add canonical 16-color names on `PALETTE_16` swatches (`WidgetInfo::selected` + tooltip, keyed by `Color` rather than positional index), `WidgetInfo::labeled` on the FG/BG color stack, and Icon + Shape + Word status redundancy (including a visible top-bar save-state word in AAA / readable-sans mode). Scope note: this PR provides widget-level `egui`/`AccessKit` metadata verified via `egui_kittest`; enabling the native desktop OS screen-reader adapter (`eframe/accesskit` dependency PR) and browser screen-reader bridge (`eframe` web runner drops `accesskit_update`) remain tracked as follow-up limitations.
- Fix `resize_handles.rs` preview outline to use a dual-tone contrasting stroke (`palette.text_inverse` + `palette.spark`) instead of hardcoded `theme::SPARK`.

## Cross-Spec Impact

- `paint-ui`: adds `A11yDark` / `A11yLight` themes, `SettingsSection::Accessibility`, `"accessibility"` preferences persistence, readable sans `>= 12.0` pt floor, `>= 28×28` pt targets, static `2.0`-pt outer focus rings, reduced flash, and named AccessKit color labels while preserving all baseline, `#209`, `#210`, and `#231` requirements and scenarios verbatim.
- `canvas-core`, `crust-cli`, `crust-api`, `crust-mcp`: unaffected; canvas pixels, drawing tools, CLI commands, OpenAPI schema, and MCP tools do not change.
- `png-io`, `telemetry`, `release-observability`, `quality-gate`, `factory-pipeline`, `error-insight`, `alerting`, `product-analytics`, `code-review`: unaffected; no new dependencies, network calls, or telemetry payloads are introduced.

## Surface Parity

- Desktop GUI: implements `A11yDark` / `A11yLight` themes, `Settings -> Accessibility`, live preview, `Cancel`/`Escape` revert, readable sans font floor, `>= 28×28` pt targets, static `2.0`-pt focus rings, reduced flash, and widget-level `egui`/`AccessKit` labels (verified via `egui_kittest`; native OS screen-reader adapter awaits an `eframe/accesskit` dependency PR) in `crust-app`, persisted in `$XDG_CONFIG_HOME/crust/preferences.json`.
- WebAssembly: shares the exact same `PaintApp`, `theme`, `chrome`, `tool_options`, `timeline`, `omni_bar`, `settings`, and `UserPreferences` (`localStorage` `crust.preferences.v1`) code on `wasm32-unknown-unknown` with zero extra network requests or font fetches (browser screen-reader bridge awaits upstream `eframe` web runner support for `accesskit_update`).
- CLI/OpenAPI/MCP: `gui-only:` accessibility themes, typography scaling, focus indicators, reduced flash overlays, AccessKit widget names, and pointer target sizing only affect `crust-app` rendering and ergonomics; CLI, OpenAPI, and MCP contracts are unaffected.
