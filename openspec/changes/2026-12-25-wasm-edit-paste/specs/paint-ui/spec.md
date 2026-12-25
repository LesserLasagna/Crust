# Delta Specification: Paint UI

## ADDED Requirements

### Requirement: WebAssembly Edit Menu Paste Reliability
`crust-app` on `wasm32` SHALL ensure `Edit -> Paste` and Omni Bar `Edit: Paste` always execute `paste_web_selection` without being suppressed by prior browser `paste` event deduplication flags, placing the browser or in-app clipboard image at `(0, 0)` as a floating selection with `"Pasted selection"` status feedback and a single `"Paste"` history step on commit.

#### Scenario: Edit -> Paste succeeds after Copy and browser clipboard fallback on WebAssembly
- GIVEN a `wasm32` `PaintApp` where a selection was copied (`Ctrl+C` or `Edit -> Copy`) and a prior browser `paste` event flag may have been set
- WHEN the user clicks `Edit -> Paste` (or runs `Edit: Paste` from the Omni Bar), including when `navigator.clipboard.read()` is denied or unavailable
- THEN `paste_web_selection` places the copied pixels at `(0, 0)` as a floating selection, updates `status_message` to `"Pasted selection"`, and records one `"Paste"` undo step when committed
