# Design: Dawn × Signalis Pixel-Terminal Design System (#209)

## Technical Decisions

1. **Dual Theme Palette & Backward-Compatible Persistence**
   - `preferences.rs` adds `UiTheme { DawnSignalis, NocturneForge }` with `#[default] DawnSignalis` serialized under `interface.theme` as `"dawn_signalis"` or `"nocturne_forge"`. Existing schema `"version": 1` files lacking `interface.theme` load cleanly with `DawnSignalis`.
   - `theme.rs` retains all existing `NocturneForge` constants and `forge_visuals()` helpers for backward compatibility and introduces `ThemePalette` (`dawn_signalis()` using exact `v1.1` WCAG AA tokens including `#FF667A` 5.80:1 error text and `#687296` 3.46:1 hairline border, `nocturne_forge()` matching existing constants).
   - `apply_theme(ctx, theme)` stores the active `UiTheme` in `ctx.data` so widgets and helpers read `active_palette(ctx)` without threading extra parameters everywhere. While `Settings` is open, `render_ui` previews `draft.theme` live; `Save` commits and persists it, while `Cancel`/`Escape` reverts to `self.state.preferences.theme`.
   - The viewport checkerboard texture tracks `checker_theme: Option<UiTheme>` and rebuilds from `palette.ground`/`palette.panel` when switching themes.

2. **Sharp `0px` Geometry, Corner Brackets, and 2-Tone Square Handles**
   - `DawnSignalis` sets `radius_frame = 0`, `radius_modal = 0`, and `use_corner_brackets = true`.
   - `theme::paint_corner_brackets(painter, rect, arm, thickness, color)` draws four crisp L-reticles using `rect_filled` (zero anti-aliasing bleed), clamping `arm` to half the shortest side. Applied on selected tool tiles, modal windows (`ui_modals`, Omni Bar, `Place Text`), and the canvas viewport frame when `use_corner_brackets` is true.
   - `theme::paint_square_handle(painter, rect, outer, inner)` renders crisp `0px` 2-tone square resize handles for both canvas (3 handles) and selection (8 handles) resize controls so handles remain readable over light and dark pixels.

3. **Parameterized Bitmap Painter & `7×7` Chrome Glyph Kit**
   - `paint_bitmap_with(painter, bounds, rows, cell_points, primary, accent)` renders `'#'` in `primary` and `'*'` in `accent.unwrap_or(primary)` snapped to physical pixels; `paint_bitmap` wraps it with `BASE_CELL_POINTS` and `None`. `paint_brand_mark` reuses `paint_bitmap_with` for its spark center dot.
   - `ActionGlyph` expands with crisp `7×7` bitmaps: `ZoomIn`, `ZoomOut`, `ZoomFit`, `PixelGrid`, `ChevronDown`, `ChevronUp`, `OmniBar`, `ResetColors`, `Plus`, `Minus`, `Clean`, `Modified`, `RotateCw`, `RotateCcw`, `FlipH`, `FlipV`, `Crop`, and `Invert`.
   - Raw Unicode glyphs in `chrome.rs` (`+`, `-`, `Timeline ▾`/`▴`, `◆`/`✔`) and `timeline.rs` (`▾`) are replaced by pixel-art `ActionGlyph` bitmaps while preserving existing AccessKit labels for screen readers and `egui_kittest`. The `"Hack"` font fallback in `theme.rs` is removed.
   - `PaintAppState::status_bar_summary()` retains its textual format (`"◆ modified"` / `"✔ clean"`) so state unit tests and the summary contract remain intact; `chrome.rs` strips the leading glyph when painting and renders `ActionGlyph::Modified` / `ActionGlyph::Clean` beside the word.

4. **Quiet Borderless Top Menu Bar & Right-Aligned Shortcut Hints**
   - Top menu triggers (`File`, `Edit`, `Image`, `View`, `Help`) render transparent and borderless at rest (`GROUND`, no resting stroke) and highlight with `surface_hover` + `accent_lavender` when hovered or open.
   - A shared `menu_item_with_hint` helper renders dropdown rows with left-aligned title text (or checkbox indicator) and right-aligned `steel` monospace shortcut hints matching `omni_bar.rs`, preserving the single command table's accessible label (`WidgetInfo`).

## SIL OFL Font Bundling Evaluation

Issue #209 requested evaluating bundling three SIL OFL fonts: `Silkscreen` (display/modal titles), `JetBrains Mono` (telemetry/controls), and `IBM Plex Sans` (modal prose/labels).

- **Repo inventory**: zero `.ttf`, `.otf`, `.woff`, or `.woff2` font files currently exist anywhere in the repository.
- **Environment constraint**: the devcontainer runs completely offline with no network fetch permitted during builds or gates.
- **WASM bundle budget**: bundling all three font families as embedded TTFs adds roughly `150–400 KiB` (uncompressed/gzipped depending on subsetting) directly into `crust_app_bg.wasm`, plus license notices and subsetting maintenance tooling.
- **Decision**: defer vendoring binary font files to a dedicated asset PR that can review license files, subsetting scripts, and measured `wasm32` size delta independently. For #209, use `egui`'s built-in crisp monospace/proportional typography and remove the `"Hack"` fallback hack so zero broken glyphs remain in chrome.
