# Tasks: WCAG AAA Accessibility Mode (`#211`)

- [x] Author and validate OpenSpec change (`proposal.md`, `design.md`, `tasks.md`, `specs/paint-ui/spec.md`)
- [x] Extend `preferences.rs` with `UiTheme::A11yDark` / `UiTheme::A11yLight`, `AccessibilityConfig`, `"accessibility"` JSON persistence, and `effective_accessibility()`
- [x] Add `SettingsSection::Accessibility`, `SettingsDraft` fields/coupling, `render_accessibility_section`, and live preview in `app.rs` (`<= 15` net lines)
- [x] Update `theme.rs` with `dark_mode`, `text_inverse`, `a11y_dark()` / `a11y_light()`, `AppliedVisualState`, `apply_visual_state`, `chrome_font_id`, `paint_focus_ring`, `relative_luminance`, and `contrast_ratio`
- [x] Route chrome fonts through `theme::chrome_font_id`, switch overloaded `palette.viewport` fg-on-accent to `palette.text_inverse`, fix `resize_handles.rs` `palette.spark`, scale `>= 28×28` pt targets, paint static `2.0`-pt outer focus rings, suppress `history_flash` under reduced flash, and add named AccessKit labels on `PALETTE_16` and FG/BG stack
- [x] Add unit tests (`theme.rs`, `state/tests/settings.rs`), app tests (`app/tests/accessibility.rs`), and `egui_kittest` tests (`tests/gui_accessibility.rs`)
- [x] Update `scripts/build-wiki` (`User-Guide.md`) and `scripts/test-build-wiki`
- [x] Run `just gate`, `gui`/`gui_tool_options`/`gui_accessibility`, `wasm32` check, `build-wasm`, `test-deploy-web`, `build-wiki`/`test-build-wiki`, and OpenSpec checks
