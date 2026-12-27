# Delta Specification: crust-api

## ADDED Requirements

### Requirement: Selection Resize and Alpha-Aware Paste Endpoints
`crust-api` SHALL expose `POST /v1/selection/resize` (`{ "width": u32, "height": u32 }`) and extend `POST /v1/selection/paste` (`at`, optional `width`/`height`, optional `alpha`) in `openapi/crust-api.yaml` and `crates/crust-app/src/api/`, validating bounds and scaling via `SelectionBuffer::resize_stretch`.

#### Scenario: POST /v1/selection/resize and POST /v1/selection/paste resize and alpha-composite
- GIVEN an authenticated `crust-api` session with an active selection or clipboard image
- WHEN `POST /v1/selection/resize` is called with valid dimensions or `POST /v1/selection/paste` is called with `at`, `width`/`height`, and `alpha: true`
- THEN the floating selection is resized with `SelectionBuffer::resize_stretch`, `alpha: true` enables Porter-Duff `source-over` compositing, and missing selections or invalid/over-budget dimensions return `400`/`404`/`413`/`422` without mutating state
