# Design: crates/crust-mcp Architecture

## Modules

1. **`src/runner.rs` — Bounded Direct-Argv `crust-cli` Runner**
   - `CliConfig` stores the `crust-cli` executable path (default `"crust-cli"`), optional default `--file`, `--session`, `--url`, and `--token` globals, and a per-invocation `timeout` (default 15 seconds).
   - `SubprocessRunner` prepends configured global defaults unless overridden by `--file` in tool argv, spawns `Command::new(&cli_bin)` directly with `Stdio::null()` stdin and piped stdout/stderr, drains both pipes on dedicated reader threads capped at 16 MiB, polls `try_wait()` with a 5ms interval against `Instant::now() + timeout`, and kills plus waits on expired processes.

2. **`src/tools.rs` — Typed MCP Tool Catalog and Argv Translation**
   - Defines JSON Schema metadata for 28 typed tools across meta/state (`health`, `state_get`, `crust_get_meta`, `crust_check_updates`), canvas (`canvas_new`, `canvas_open`, `canvas_save`, `canvas_resize`, `canvas_clear`, `canvas_png`), draw (`draw_stroke`, `draw_shape`, `draw_fill`, `draw_text`, `draw_eyedropper`), selection (`selection_set`, `selection_move`, `selection_commit`, `selection_cancel`, `selection_cut`, `selection_copy`, `selection_paste`, `selection_delete`, `selection_crop`), transforms (`transform_apply`), history (`history_undo`, `history_redo`), and view (`view_zoom`).
   - Translates validated JSON arguments into exact `crust-cli` argv vectors terminating with `--json`, propagating optional per-call `"file"` via `--file <path>`.

3. **`src/protocol.rs` — JSON-RPC 2.0 MCP Stdio Handler**
   - Processes newline-delimited JSON-RPC 2.0 frames over `BufRead` / `Write` (`serve_io` / `handle_line`).
   - Supports `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call` (returning JSON text content plus an MCP `image` block when `canvas_png` emits `png_base64`, marking `isError: true` on non-zero CLI exits), `resources/list`, `resources/read` (`crust://state`, `crust://canvas.png`, `crust://openapi.yaml`), and `prompts/list`, `prompts/get` (`pixel_art_sprite`, `annotate_screenshot`, `inspect_and_transform`).

4. **`src/lib.rs` & `src/main.rs` — Public Entrypoints & Server CLI Flags**
   - `crust_mcp::{parse_server_args, serve_io, serve_stdio}` cleanly separates CLI configuration parsing (`--cli`, `--file`, `--session`, `--url`, `--token`, `--timeout-ms`, `-h`/`--help`, `-V`/`--version`) from stdio execution for in-process protocol testing.
