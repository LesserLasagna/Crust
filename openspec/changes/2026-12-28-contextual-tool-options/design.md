# Design: Contextual Tool Options Panel & Workspace Layout (#210)

## Technical Decisions

1. **Sidebar Width & Slim Rail Alternative**
   - `WorkspaceLayout::ContextualSidebar` (default) preserves the exact `176.0` pt left panel width so existing layout invariants (`palette_16_grid_fits_all_16_swatches_inside_sidebar`, `compact_sidebar_tool_glyphs_stay_inside_tiles_at_quarter_dpi`) stay green.
   - `WorkspaceLayout::SlimRailTopStrip` renders a secondary `egui::Panel::top("tool_options_strip")` wrapped in `egui::ScrollArea::horizontal()` (auto-shrink) so narrow viewports never clip controls, paired with a slim `52.0` pt left rail (`egui::Panel::left("tool_panel")`) showing a single column of `36×36` tool tiles. All 16 palette swatches remain one-click reachable in the top strip.

2. **Contextual `02 // <TOOL>` Options & Stops**
   - Header reads `02 // <TOOL>` (`PENCIL`, `ERASER`, `LINE`, `RECT`, `ELLIPSE`, `TEXT`, `SELECT`, `FILL`, `EYEDROPPER`) with live telemetry badge.
   - The 8-block chunky pixel pip gauge uses stops `[1, 2, 4, 8, 12, 16, 32, 64]`, filled with `palette.accent_coral` and unfilled with `palette.viewport`. Each block is clickable/draggable; `[-]` and `[+]` step size down/up via `decrement_brush_size`/`increment_brush_size`.
   - `DragValue` covers `1..=64 px` with `palette.border_violet` outline.
   - Six `10×10` pixel-dot preset cards represent `[1, 2, 4, 8, 16, 32]` using `brush_dot_bitmap(preset)` painted via `paint_bitmap_with`; active cards highlight with `accent_coral` and corner brackets when `palette.use_corner_brackets` is true.
   - Live 1:1 checkerboard stamp preview measures `36×36` (sidebar) or `28×28` (top strip), paints an alternating checkerboard interior, draws the centered 1:1 stamp clamped to the interior (`primary_color` for Pencil/Line/Rect/Ellipse, `secondary_color`/erase tint for Eraser), and marks a `palette.spark` corner overflow tick when `size > inner`.
   - `Rect` and `Ellipse` show a 2-tile pixel-art segmented toggle (`Outline` with `ActionGlyph::ShapeOutline`, `Filled` with `ActionGlyph::ShapeFilled`) plus the stroke-width controls.
   - `Text` exposes font-size preset tiles `[8, 16, 24, 32, 48, 64]` (multiples of `GLYPH_HEIGHT = 8` matching `normalize_font_size`) and a compact `DragValue` (step `8`, `8..=128 px`) labelled `"Text size:"` so `query_all_by_label("Font size:")` uniquely targets the `Place Text` overlay. Controls stay accessible both before and during placement via `state.set_font_size(...)`.
   - `Select` exposes a 6-action pixel-art grid (`Cut`, `Copy`, `Paste`, `Crop`, `Flip H`, `Flip V`) using `ActionGlyph::{Cut, Copy, Paste, Crop, FlipH, FlipV}`. `Cut` and `Crop` are enabled iff `state.selection.is_some()`; the other four are always enabled. Actions route through `self.run_omni_command(...)` (with `Crop` calling `self.state.crop_to_selection()`) to preserve `wasm32` button-paste parity.
   - `Fill` and `Eyedropper` display a framed active swatch (`36×36` sidebar / `26×26` strip) alongside `#RRGGBB` hex and `RGB(r, g, b)` telemetry for primary and secondary colors.

3. **Workspace Layout Persistence & Live Preview**
   - `WorkspaceLayout { ContextualSidebar, SlimRailTopStrip }` (`#[default] ContextualSidebar`) serializes under `"interface"."workspace_layout"` as `"contextual_sidebar"` or `"slim_rail_top_strip"`. Omitted v1 JSON fields default to `ContextualSidebar` and parse leniently via `from_str_lossy`.
   - `render_ui` resolves `active_layout` live from `ActiveModal::Settings(draft).workspace_layout` when Settings is open, else `self.state.preferences.workspace_layout`, giving instant live preview and automatic revert on `Cancel`/`Escape`.

4. **Color Reset & Module Split**
   - Color setters (`set_primary_color`, `set_secondary_color`, `swap_colors`) move from `crates/crust-app/src/state.rs` into `crates/crust-app/src/state/colors.rs` so `state.rs` stays well below the 1500-line file cap.
   - `PaintAppState::reset_colors()` sets `primary_color` to `Color::BLACK` (`#000000`) and `secondary_color` to `Color::WHITE` (`#FFFFFF`), syncing any open `text_entry.color` and marking `texture_dirty = true` only when it changed.

5. **Sub-1x DPI Containment**
   - All bitmap slots and button sizes derive from `bitmap_logical_size` so `1.0`, `0.5`, and `0.25` ppp never overflow or clip pixel cells outside their tiles.
