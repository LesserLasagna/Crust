# Proposal: Factory UI Design System

## Why

GitHub Issue #8 requests aligning Crust with the **Factory UI** design system
(`forge` theme over `nocturne` base, dark-only) documented in
[Foundry's design-system documentation](https://github.com/LesserLasagna/foundry/blob/main/docs/design-system.md)
so Crust shares the exact
surfaces, hairlines, accent tokens, geometry, and terse status vocabulary of the
rest of the Foundry/agent-factory ecosystem.

## What Changes

- **Affected crate**: `crust-app` (zero new external crate dependencies; zero
  `Cargo.lock` or `deny.toml` changes).
- **`crates/crust-app/src/theme.rs`**: Add a centralized theme module defining
  the `forge` over `nocturne` color tokens, frame/modal corner radii (`4px` /
  `8px`), 1px violet hairline stroke helper, and `apply_forge_theme(&egui::Context)`.
- **`crates/crust-app/src/app.rs` & `main.rs`**: Apply `apply_forge_theme` on
  startup/render, style panels (`GROUND` / `PANEL` / `VIEWPORT`), tool buttons,
  palette swatches, modals, and viewport checkerboard surround without drop
  shadows, emojis, or animations, and avoiding low-contrast token pairings.
- **`crates/crust-app/src/state.rs`**: Update `status_bar_summary()` to use
  middle-dot (`·`) separators and glyph-plus-word state (`◆ modified` /
  `✔ clean`), while preserving `*` in `window_title()`.

## Out of Scope

- Bundling custom font binaries (such as JetBrains Mono TTF) into the binary.
- Light mode or runtime theme switching (`forge` over `nocturne` is dark-only).
- Changing `crust-core` pixel/drawing semantics or `PALETTE_16` paint colors.
