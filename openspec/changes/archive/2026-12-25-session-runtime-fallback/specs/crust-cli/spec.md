# Delta Specification: crust-cli

## MODIFIED Requirements

### Requirement: Live Session and Headless File Execution Modes
`crust-cli` SHALL connect by default to a running `crust` session via `$XDG_RUNTIME_DIR/crust/session.json` (or `/tmp/crust-runtime-<uid>/crust/session.json` on Linux when `XDG_RUNTIME_DIR` is unset) using the OpenAPI HTTP contract, and SHALL support `--file <path.png>` headless execution directly against `crust-core` without a display server.

#### Scenario: Live HTTP session control and offline headless PNG editing
- GIVEN either a live `session.json` pointing to `crust-app` or `--file /tmp/work.png` with no display server
- WHEN `crust-cli draw rect` runs with coordinates and `--json`
- THEN live mode calls `POST /v1/draw/shape` with the Bearer token, and headless `--file` mode loads, mutates, saves the PNG via `crust-core`, and exits `0`

#### Scenario: Automatic discovery refuses a session file other users could have written
- GIVEN a Unix system (the current user is established through `/proc/self` because `unsafe_code` is forbidden, so Linux supports automatic discovery and Unix systems without `/proc` fail closed) where `$XDG_RUNTIME_DIR/crust` is a symbolic link, is writable by group or others, or is not owned by the current user, or where `session.json` is a symbolic link, not a regular file, not owned by the current user, has permissions other than `0600`, or is larger than 64 KiB, or where the current user cannot be established
- WHEN `crust-cli` (directly or through `crust-mcp`) resolves a live session without `--session`, `--url`, or `--file`, including for `update check`
- THEN it exits with a runtime error naming the refused file and sends no request (and `update check` returns the refusal instead of falling back to GitHub), checks ownership and permissions on the opened file it reads, never modifies or deletes anything in that directory, and still accepts an explicit `--session <path>` or `--url` with a token

#### Scenario: Automatic discovery uses per-user fallback directory when XDG_RUNTIME_DIR is unset
- GIVEN a Linux system where `XDG_RUNTIME_DIR` is unset or empty and `/tmp/crust-runtime-<uid>/crust/session.json` satisfies ownership, non-symlink, and `0700`/`0600` permission checks
- WHEN `crust-cli` (directly or through `crust-mcp`) runs without `--session`, `--url`, or `--file`
- THEN it auto-discovers `/tmp/crust-runtime-<uid>/crust/session.json` and executes against the live `crust` session
