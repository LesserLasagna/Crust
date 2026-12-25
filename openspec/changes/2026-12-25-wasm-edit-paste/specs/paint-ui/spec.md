# Delta Specification: Paint UI

## MODIFIED Requirements

### Requirement: WebAssembly Browser Clipboard Image Copy and Paste
`crust-app` on `wasm32` SHALL bridge `Copy` (`Ctrl+C`), `Cut` (`Ctrl+X`), and `Paste` (`Ctrl+V`, `Edit -> Paste`, and Omni Bar `Edit: Paste`) to the browser OS clipboard via `paste` events, `navigator.clipboard.read()`, and `navigator.clipboard.write()` (`image/png`) without suppression by prior `paste` deduplication flags, decoding within `16384x16384`, `32 MiB` PNG, and `64 MiB` RGBA8 bounds with in-app fallback, undo/cancel parity, modal/text suppression, and zero network calls.

#### Scenario: Browser paste event and clipboard read place decoded image as floating selection
- GIVEN a `wasm32` canvas with no modal or text input focused
- WHEN a `paste` event delivers a supported image item (`image/png`, `image/jpeg`, `image/webp`, `image/gif`, or `image/bmp`) or `Ctrl+V` / `Edit -> Paste` / Omni Bar `Edit: Paste` reads one via `navigator.clipboard.read()` (transcoding supported non-PNG blobs to PNG client-side after header dimension preflight, prioritizing `image/png` and then supported formats over unsupported ones)
- THEN `decode_bounded_clipboard_png` enforces `1..=16384`, `32 MiB` PNG, and `64 MiB` RGBA8 limits, places the image as a floating selection at `(0, 0)` (auto-expanding with `secondary_color` if larger), `Escape` restores the pre-paste canvas, and committing supports a single undo step, while unsupported image formats are rejected without mutating the canvas

#### Scenario: Browser copy and cut write PNG blob with graceful in-app fallback
- GIVEN an active selection or whole canvas on `wasm32`
- WHEN `Copy` or `Cut` runs with `navigator.clipboard.write()` permitted vs denied or unavailable
- THEN the in-app clipboard updates immediately and `WebClipboardIntent::WritePng` writes `image/png` via `ClipboardItem`, while permission denial or unavailability preserves the in-app buffer (`ClipboardSync::LocalOnly`) with a non-failing status message

#### Scenario: Browser paste suppresses modal/text conflicts and falls back cleanly
- GIVEN an open modal, focused text input, empty/denied browser clipboard, or oversized/invalid image payload (including after a prior browser `paste` event flag)
- WHEN a browser `paste` event or `Ctrl+V` / `Edit -> Paste` / Omni Bar `Edit: Paste` executes
- THEN browser image paste is ignored while a modal or text input is active (preserving text paste), empty or denied reads fall back to the in-app clipboard (`"Pasted selection"` status, single `"Paste"` undo step on commit) or report a non-failing status, invalid or oversized payloads leave the canvas intact with an error status, and zero outbound network requests occur
