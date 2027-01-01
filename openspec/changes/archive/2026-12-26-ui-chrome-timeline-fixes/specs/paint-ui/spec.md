## ADDED Requirements

### Requirement: Sidebar Palette Grid Fit, Slider Rail Contrast, Chip Selection, and Crisp Timeline Thumbnails
`crust-app` SHALL fit all 16 `PALETTE_16` swatches in an 8×2 grid inside the 176pt sidebar, render the `STROKE` slider rail with `VIEWPORT` fill against `PANEL`, render `compact_labeled_chip_button` with `TileMode::Selected` when `enabled` and `selected == Some(true)` (including `Timeline`), and render timeline thumbnails with `TextureOptions::NEAREST` over a checkerboard backing while keeping tool `B` named `Pencil`.

#### Scenario: All 16 palette swatches fit inside the sidebar and stroke slider rail contrasts with PANEL
- GIVEN `PaintApp` rendered on Desktop or `wasm32` at default sidebar width (`176pt`)
- WHEN the left sidebar renders the `STROKE` and `COLORS` sections
- THEN all 16 `PALETTE_16` swatches lie within the sidebar's horizontal bounds in an 8×2 grid, the stroke slider track uses a darker fill than `PANEL`, and the section header reads `STROKE` while tool `B` remains `Pencil` in tooltips and the status bar

#### Scenario: Timeline toggle chip shows active styling and thumbnails use NEAREST over checkerboard
- GIVEN `PaintApp` with `show_history_timeline == true` and a canvas with transparent pixels
- WHEN the status bar and history timeline render
- THEN the `Timeline ▾` chip renders with `ACCENT_CORAL` selected fill, timeline thumbnail textures use `TextureOptions::NEAREST`, and a checkerboard quad is painted behind each fitted thumbnail
