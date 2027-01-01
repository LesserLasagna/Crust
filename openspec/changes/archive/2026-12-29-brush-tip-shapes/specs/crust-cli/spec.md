## ADDED Requirements

### Requirement: Brush Tip Flag for Stroke Drawing
`crust-cli draw stroke` SHALL accept optional `--tip <round|square|pixel_1px|diamond|dither>` (default `round`) in both live HTTP session mode (`POST /v1/draw/stroke`, omitting `"tip"` when `round` for compatibility with older desktop sessions and sending `"tip"` for non-`round` tips) and `--file` headless mode (`draw_brush_stamp_styled`), include `brush_tip` in headless state JSON, and exit with code `2` on unknown `--tip` values.

#### Scenario: CLI draw stroke renders brush tips headlessly and forwards tip in live mode
- GIVEN a target PNG via `--file` or a live `crust` session
- WHEN `crust-cli draw stroke --tip square --size 5 --point 4,4 --json` runs
- THEN headless mode rasterizes a `5x5` square stamp and emits `brush_tip` in state JSON, while live mode sends `"tip": "square"` to `POST /v1/draw/stroke`

#### Scenario: Invalid CLI --tip exits with code 2
- GIVEN `crust-cli draw stroke --tip triangle --point 0,0`
- WHEN CLI argument parsing runs
- THEN stderr reports the invalid tip value and the process exits with code `2`
