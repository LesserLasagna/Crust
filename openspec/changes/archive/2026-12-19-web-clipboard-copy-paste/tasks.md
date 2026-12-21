# Tasks: WebAssembly Browser Clipboard Image Copy and Paste (#114)

- [x] Author OpenSpec change `2026-12-19-web-clipboard-copy-paste` and update `openspec/specs/paint-ui/spec.md` `## Surface Parity`.
- [x] Expose shared cross-target `decode_bounded_clipboard_png` and `encode_clipboard_png` helpers in `crates/crust-app/src/clipboard.rs` (reused by native `read_bounded_png`).
- [x] Add `crates/crust-app/src/state/web_clipboard.rs` (`WebClipboardIntent`, FIFO queue, copy/cut/paste completion handlers) and extract `place_pasted_patch` in `crates/crust-app/src/state/clipboard.rs` with minimal wiring in `state.rs`.
- [x] Add `crates/crust-app/src/web_clipboard.rs` (`#[cfg(target_arch = "wasm32")]` `WebClipboardBridge`) and wire `pump_web_clipboard` into `crates/crust-app/src/app.rs` with modal/text paste suppression.
- [x] Add unit tests in `crates/crust-app/src/clipboard.rs` and `crates/crust-app/src/state/tests/web_clipboard.rs` covering PNG bounds, intent queuing, copy/cut fallback, paste auto-expand + single undo + `Escape` restore, modal/text suppression, and empty/denied fallback.
- [x] Build WebAssembly bundle (`scripts/in-container scripts/build-wasm /tmp/crust-wasm-dist`) and verify `scripts/test-deploy-web`, `scripts/test-build-wiki`, `scripts/in-container cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo nextest run`, and OpenSpec validation.
- [x] Archive change under `openspec/changes/archive/2026-12-19-web-clipboard-copy-paste/` after implementation passes verification, promoting the `ADDED` requirement into `openspec/specs/paint-ui/spec.md`.
