# Delta Specification: crust-cli

## ADDED Requirements

### Requirement: Canvas Image Placement Subcommand
`crust-cli` SHALL expose `canvas place --path <file.png> [--at <x,y>] [--commit]` in both live HTTP session mode (`POST /v1/canvas/place`) and `--file <target.png>` headless mode, validating PNG bounds/budget via `Canvas::load_png`, auto-expanding the canvas if larger, and alpha-compositing the placed image at `--at` (default `0,0`).

#### Scenario: Headless and live canvas place composite PNG at target coordinates
- GIVEN a target canvas (via `--file` or a live `crust` session) and a valid source PNG file with transparent and opaque pixels
- WHEN `crust-cli canvas place --path <src.png> --at 10,20 --json` runs (with `--commit` in live mode)
- THEN headless mode composites the source PNG onto the target canvas at `(10, 20)` with Porter-Duff `source-over` alpha blending and saves the updated PNG, live mode dispatches `POST /v1/canvas/place` with Bearer auth, and invalid paths or oversized PNG files exit non-zero without mutating the target
