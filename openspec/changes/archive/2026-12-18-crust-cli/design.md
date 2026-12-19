# Design: crates/crust-cli Architecture

## Modules

1. **`src/cli.rs` — Deterministic Argument Parser**
   - Scans global flags (`--json`, `--file <path>`, `--session <path>`, `--url <url>`, `--token <token>`, `-h`/`--help`) anywhere in argv before or after subcommands while preserving negative numbers like `-10` as positional/flag values when attached to coordinate flags (`--x -5`, `--dx -3`, etc.).
   - Parses typed `Command` variants and validates dimensions (`1..=16384`), `#RRGGBB`/`#RRGGBBAA` hex colors, brush sizes (`1..=64`), text scale (`1..=16`), history steps (`1..=100`), zoom factors (`0.25..=16.0`), and selection coordinates up front, mapping usage/parse errors deterministically to exit code `2`.

2. **`src/live.rs` — Live OpenAPI 3.1 HTTP Client**
   - Resolves endpoint `{url, token}` from explicit `--url` + `--token`, `--session <path>`, or `$XDG_RUNTIME_DIR/crust/session.json`.
   - Uses a `ureq::Agent` with `proxy(None)`, 5s timeout, `http_status_as_error(false)`, and `Authorization: Bearer <token>` on `/v1/*`.
   - Maps HTTP `200` JSON/PNG responses to stdout (`--json`, human summary, or `--out <path>` / stdout for PNG bytes) and maps non-2xx / transport failures to structured JSON errors (with `--json`) or stderr messages + exit code `1`.

3. **`src/headless.rs` — Offline PNG Mode (`--file <path.png>`)**
   - Loads `<path.png>` via `crust_core::Canvas::load_png` (or initializes/overwrites with `canvas new --width W --height H`) without a display server.
   - Executes `state`, `canvas {new, save, resize (crop|stretch), clear, png}`, `draw {stroke, shape, fill, text, eyedropper}`, and `transform`, saving updated PNG output atomically back to `--file` (`--out` optional override) and returning structured JSON identical in schema to `crust-api`.

4. **`src/lib.rs` & `src/main.rs` — Dispatch & Exit Codes**
   - `crust_cli::run(args, out, err) -> u8` routes `--help`/`-h` (`0`), offline `version` / `openapi`, `--file` (`headless`), or `live` HTTP mode cleanly so integration tests exercise exact stdout, stderr, and exit codes in-process.
