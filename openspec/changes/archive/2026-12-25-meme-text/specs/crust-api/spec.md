# Delta Specification: crust-api

## ADDED Requirements

### Requirement: Aligned and Outlined Text Drawing Endpoint
`crust-api` SHALL extend `POST /v1/draw/text` in `openapi/crust-api.yaml` and `crates/crust-app/src/api/` with optional `align` (`"left" | "center" | "right"`), `outline_width` (`0..=8`), and `outline_color` (`Color`) fields, rejecting invalid values (`400`/`422`) without mutating state.

#### Scenario: POST /v1/draw/text applies alignment and outline or rejects invalid options
- GIVEN an authenticated `crust-api` session
- WHEN `POST /v1/draw/text` is called with `align: "center"`, `outline_width: 2`, and `outline_color` vs an invalid `align` or `outline_width: 9`
- THEN valid requests rasterize via `draw_text_styled` with a single `"Place text"` history entry, and invalid requests return `400`/`422` without mutating canvas or history
