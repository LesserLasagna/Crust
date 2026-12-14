# Tasks: Factory UI Design System

## 1. Theme Tokens & Visuals (`crust-app`)
- [x] Add `crates/crust-app/src/theme.rs` with all `forge` over `nocturne` color constants, radii/stroke constants, `apply_forge_theme(&egui::Context)`, and unit tests.
- [x] Declare `mod theme;` in `crates/crust-app/src/main.rs` and apply `theme::apply_forge_theme` cleanly in `PaintApp`.

## 2. UI Surfaces & Status Copy (`crust-app`)
- [x] Update `crates/crust-app/src/app.rs` panels, section headers (`SPARK`), active tool/swatch borders (`ACCENT_CORAL` / `BORDER_VIOLET`), central viewport (`VIEWPORT`), modals (`RADIUS_MODAL`, `STATUS_ERROR`), and status bar styling without drop shadows, emojis, or motion.
- [x] Update `PaintAppState::status_bar_summary()` and tests in `crates/crust-app/src/state.rs` to join facts with ` · ` and use `◆ modified` / `✔ clean`.

## 3. Verification & OpenSpec Archive
- [x] Verify `scripts/factory-intake factory-design-system` passes.
- [x] Verify `scripts/in-container --no-fetch just gate` prints `gate: PASSED, every step ran` (>= 90% coverage) and `cargo build --release --locked --offline -p crust-app` succeeds.
- [ ] On handoff, archive `factory-design-system` into `openspec/specs/` via `scripts/openspec archive factory-design-system --yes` and mark `WI-006` done.
