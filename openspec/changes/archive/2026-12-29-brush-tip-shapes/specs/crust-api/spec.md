## ADDED Requirements

### Requirement: Brush Tip Selection on Stroke Endpoint
`crust-api` SHALL define `BrushTip` (`round`, `square`, `pixel_1px`, `diamond`, `dither`, default `round`) in `openapi/crust-api.yaml`, accept optional `tip` on `POST /v1/draw/stroke` (updating `PaintAppState`'s active tip and rasterizing with `draw_brush_stamp_styled`), require `brush_tip` on `GET /v1/state`, and reject unknown `tip` values without mutating state.

#### Scenario: POST /v1/draw/stroke applies requested tip and GET /v1/state reports brush_tip
- GIVEN an authenticated `crust-api` session
- WHEN `POST /v1/draw/stroke` is sent with each valid `tip` (`round`, `square`, `pixel_1px`, `diamond`, `dither`) followed by `GET /v1/state`
- THEN the stroke rasterizes using that `BrushTip`, `GET /v1/state` returns the matching `brush_tip`, and omitting `tip` defaults to `round`

#### Scenario: Invalid tip value is rejected without mutating state
- GIVEN an authenticated `crust-api` session with a clean canvas
- WHEN `POST /v1/draw/stroke` is sent with `"tip": "star"`
- THEN the request fails with a validation error (`422` / `400`) and leaves the canvas, history, and `brush_tip` unchanged
