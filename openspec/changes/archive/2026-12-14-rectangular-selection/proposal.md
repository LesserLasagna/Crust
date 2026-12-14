# Proposal: Rectangular Selection

## Why

Classic MS Paint users rely on rectangular selection as the core workflow for
repositioning regions, deleting areas cleanly, duplicating parts of an image,
and cropping canvases without starting over. Crust currently supports pixel
drawing, flood fill, shapes, and resizing, so adding rectangular selection is the
highest-leverage next step in the minimal Paint feature set.

## What Changes

- **Affected crates**: `crust-core` and `crust-app` (zero new external crate
  dependencies; zero `deny.toml` changes).
- **`crust-core`**: Add `SelectionRect` (normalized, canvas-clamped non-empty
  bounds) and `SelectionBuffer` (detached RGBA8 patch), plus `Canvas` helpers
  `copy_region`, `clear_region`, `blit_region`, `crop`, and non-mutating
  `copy_rgba_with_selection_preview`.
- **`crust-app`**: Add `Tool::Select` (`S` shortcut), drag-to-select and
  drag-to-move floating selection lifecycle, contrasting dashed selection
  overlay, `Edit` menu actions and shortcuts (`Cut` `Ctrl+X`, `Copy` `Ctrl+C`,
  `Paste` `Ctrl+V`, `Delete` `Delete`/`Backspace`, `Crop to Selection`), all
  integrated with bounded `History` and modal input suppression.

## Out of Scope

- Freeform / lasso or magic-wand selection.
- OS system clipboard image integration (`arboard` / Wayland clipboard).
- Selection rotation, flipping, or scaling handles.
- Transparent-background key-color selection mode.
