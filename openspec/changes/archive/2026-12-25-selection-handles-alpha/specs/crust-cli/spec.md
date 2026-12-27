# Delta Specification: crust-cli

## ADDED Requirements

### Requirement: Selection Resize and Alpha-Aware Paste Subcommands
`crust-cli` SHALL expose `select resize --width <W> --height <H>` and extend `select paste [--at <x,y>] [--width <W> --height <H>] [--alpha]` in live HTTP session mode, validating dimensions and dispatching `POST /v1/selection/resize` and `POST /v1/selection/paste` with Bearer auth.

#### Scenario: CLI select resize and select paste with dimensions and alpha dispatch live routes
- GIVEN a live `crust` session with an active selection or clipboard image
- WHEN `crust-cli select resize --width 40 --height 30 --json` or `crust-cli select paste --at 5,6 --width 20 --height 15 --alpha --json` runs
- THEN `crust-cli` sends `POST /v1/selection/resize` or `POST /v1/selection/paste` with the matching JSON payload and exits `0` on success (or exits non-zero without mutating state on invalid dimensions or headless mode)
