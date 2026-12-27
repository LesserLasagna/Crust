# Delta Specification: crust-cli

## ADDED Requirements

### Requirement: Aligned and Outlined CLI Text Drawing
`crust-cli draw text` SHALL accept optional `--align <left|center|right>`, `--outline-width <0..=8>`, and `--outline-color <HEX>` flags in both live HTTP (`POST /v1/draw/text`) and `--file` headless modes, rejecting invalid alignment values or out-of-range outline widths with exit code `2`.

#### Scenario: CLI draw text renders aligned outlined multi-line text headlessly and live
- GIVEN a target canvas (`--file` or live session) and multi-line text
- WHEN `crust-cli draw text --x 40 --y 20 --text $'TOP\nBOTTOM' --align center --outline-width 2 --outline-color '#000000' --json` runs
- THEN headless mode renders via `draw_text_styled`, live mode sends `align`, `outline_width`, and `outline_color` to `POST /v1/draw/text`, and invalid `--align` or `--outline-width 9` exits with code `2`
