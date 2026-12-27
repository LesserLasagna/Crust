# Delta Specification: crust-api

## ADDED Requirements

### Requirement: Canvas Image Placement Endpoint
`crust-api` SHALL expose `POST /v1/canvas/place` in `openapi/crust-api.yaml` and `crates/crust-app/src/api/` accepting `{ "path": "<file.png>", "at": { "x": 0, "y": 0 }, "commit": false }`, decoding and validating the PNG via `Canvas::load_png` and `MAX_CANVAS_RGBA_BYTES`, placing an alpha-composited floating selection (or committing immediately when `commit` is `true`), and returning structured HTTP error codes (`400`/`404`/`413`/`422`) without mutating state on failure.

#### Scenario: POST /v1/canvas/place places floating or committed image onto live canvas
- GIVEN an authenticated `crust-api` session with an active `PaintAppState`
- WHEN `POST /v1/canvas/place` is called with a valid PNG `path`, optional `at`, and `commit: false` vs `commit: true`
- THEN `commit: false` places an alpha-composited floating selection at `at` (default `(0, 0)`), `commit: true` composites and commits a single `"Place Image"` undo snapshot, and missing or oversized PNG files return `404`/`413`/`422` without mutating canvas or history
