# Design: Fallback `session.json` Path When `XDG_RUNTIME_DIR` Is Unset

## Security & Pure-Safe Constraints

- `unsafe_code = "forbid"` is enforced workspace-wide, so `libc::getuid()` is not used.
- Current user UID is obtained safely on Linux via `std::fs::metadata("/proc/self").ok().map(|m| m.uid())` (failing closed to `None` on Unix systems without `/proc/self`).

## Fallback Path Resolution

1. **Base Runtime Directory**:
   - If `XDG_RUNTIME_DIR` is set and non-empty, use `$XDG_RUNTIME_DIR` (unchanged).
   - Otherwise, on Unix, resolve `uid = std::fs::metadata("/proc/self")?.uid()` and use `/tmp/crust-runtime-<uid>`.
2. **Writer (`crates/crust-app/src/api/mod.rs`)**:
   - Ensure `/tmp/crust-runtime-<uid>` (when using fallback) and `<base>/crust` exist as real directories (never symlinks), owned by `uid`, restricted to `0700`.
   - Write `session.json` with `0600` permissions (never following symlinks) and remove it on clean shutdown.
3. **Reader (`crates/crust-cli/src/live.rs`)**:
   - `default_session_path()` resolves `<base>/crust/session.json` using the same `XDG_RUNTIME_DIR` -> `/tmp/crust-runtime-<uid>` rule.
   - `read_session_file()` applies the existing trust checks on both `<base>/crust` (plus `/tmp/crust-runtime-<uid>` when using fallback: not a symlink, owned by `uid`, no group/other write bits) and `session.json` (regular file, not a symlink, owned by `uid`, mode `0600`, `<= 64 KiB`).
4. **MCP (`crates/crust-mcp`)**:
   - Delegates through `crust-cli`, so `crust-mcp` automatically discovers the fallback `session.json` when `XDG_RUNTIME_DIR` is unset.
