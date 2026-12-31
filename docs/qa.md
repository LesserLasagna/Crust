# Interactive QA

## Automated GUI checks

The headless egui harness drives the real application render entry point,
clicks controls, sends keyboard input, and checks the accessibility tree.
It needs no display server or external service.

```sh
scripts/in-container cargo test -p crust-app --test gui --locked
```

Core PNG round trips and malformed input checks run separately:

```sh
scripts/in-container cargo test -p crust-core --test png_io --locked
```

## Native desktop smoke test

Run `cargo run -p crust-app --bin crust --locked` in a desktop-capable
development environment. The isolated gate container has no display.

1. Confirm a white 800x600 canvas, Pencil selected, and 100% zoom.
2. Draw a stroke, undo it, then redo it. Switch to Eraser and erase part.
3. Draw each shape, cancel a preview with Escape, then commit another.
   Hold Shift while dragging a Rect, Ellipse, and Line: the preview and the
   committed shape are a square, a circle, and a 45-degree line. Press and
   release Shift mid-drag and check that the preview follows.
4. Fill an enclosed shape. Pick its color with Eyedropper.
   Press T, click the canvas, type text, change the font size, and check the
   live preview. Press Enter: the text appears in the primary color and one
   undo removes it. Place another text and press Escape: nothing changes.
5. Zoom in and out. Check that the pointer still paints the expected pixel.
   Press Ctrl+G (or View -> Pixel Grid): at 400% and above, thin lines
   appear between canvas pixels; at 200% they disappear. Save with the grid
   on and check that the PNG has no grid lines.
   Check the history timeline above the status bar: each edit adds a named
   thumbnail, clicking an earlier or later one jumps there, and undo/redo
   briefly outline the changed region. Collapse it with the strip collapse button,
   the status bar `Timeline` toggle, or View -> History Timeline, and expand
   it again with the status bar toggle or View -> History Timeline.
   Press Ctrl+K (or Ctrl+Shift+P, or View -> Command Palette...): type part
   of a command name, move with Up/Down, and run it with Enter or a click
   anywhere on its row. Hold Enter: the command runs once. With a text draft
   open, close the palette with Escape and check that typing continues in
   the draft.
6. Save to a temporary PNG, open it, and compare the drawing.
7. Open a missing or invalid PNG. Check the error and cancel the dialog.
8. Create a new canvas and resize it. Try zero and nonnumeric dimensions.
9. Quit and restart. Confirm telemetry remains disabled without opt-in.

Record the commit, OS/display backend, steps, expected result, actual result,
and a screenshot for failures. Never attach private drawings or file paths.
