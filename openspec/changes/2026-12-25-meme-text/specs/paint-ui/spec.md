# Delta Specification: Paint UI

## ADDED Requirements

### Requirement: Meme Text Alignment, Outline, Color Controls, and Preview Dragging
`crust-app` SHALL extend `Place Text` on desktop and `wasm32` with multi-line input (`Shift+Enter` newline, `Enter`/`Place` single-undo commit), `Left`/`Center`/`Right` alignment, foreground color and outline width (`0..=8`) / outline color controls, and dragging the live text preview on the canvas to reposition `origin` without mutating the canvas until committed.

#### Scenario: Multi-line, alignment, outline, and preview drag commit as one undo step
- GIVEN an open `Place Text` overlay on desktop or `wasm32`
- WHEN the user enters multi-line text, selects `Center` alignment, sets `outline_width` and `outline_color`, drags the live preview on the canvas to a new `origin`, and presses `Enter` (or `Place`)
- THEN the preview updates live without dirtying the canvas, dragging repositions `origin` without committing early, `Enter` rasterizes `draw_text_styled` as one `"Place Text"` undo step, and `Escape` discards all changes cleanly
