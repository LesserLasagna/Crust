# Delta Specification: Paint UI

## ADDED Requirements

### Requirement: Interactive Selection Resize Handles and Alpha-Aware Paste
`crust-app` SHALL render 8 corner/edge resize handles on active and floating selections across desktop and `wasm32` (inert behind modals), lifting stationary selections on drag, scaling via `SelectionBuffer::resize_stretch` with `Shift` aspect-ratio lock, moving on interior drag, compositing pasted RGBA patches with transparency via `composite_region`, committing in one undo step, and cancelling on `Escape`.

#### Scenario: Dragging inside selection moves it and dragging resize handles scales with Shift lock
- GIVEN an active or floating selection on desktop or `wasm32`
- WHEN the user drags inside the selection bounds vs drags any of the 8 corner/edge handles (with or without `Shift`)
- THEN dragging inside moves the floating selection without starting a new marquee, dragging a handle previews nearest-neighbor scaling (`Shift` preserves original aspect ratio) with the opposite anchor pinned, `Enter` or clicking outside commits a single undo step, and `Escape` restores the pre-drag canvas

#### Scenario: Pasting RGBA image with transparency composites over underlying canvas
- GIVEN a painted canvas and a pasted RGBA patch containing both transparent (`alpha = 0`) and opaque (`alpha = 255`) pixels
- WHEN the patch is pasted as a floating selection and committed
- THEN transparent pixels preserve the underlying canvas pixels in both the live preview and the committed canvas
