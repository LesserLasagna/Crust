# WI-001: Bootstrap Workspace, Container Gate, and GitHub Repository

- **Status**: `done`
- **Crates**: `crust-core`, `crust-app`
- **Branch / Commit**: `main` (`4516975`)

## Scope
Initialize the `Crust` repository from `rust-devcontainer` (`v0.1.0`), create the
two-crate Rust workspace (`crust-core` + `crust-app`), configure git hooks and
strict lints (`Cargo.lints.toml`), pass `scripts/in-container just gate`, and
publish to `https://github.com/LesserLasagna/Crust`.

## Acceptance Criteria
- [x] Git repo initialized with `lesserlasagna` identity and `.githooks` installed.
- [x] `rust-devcontainer` template v0.1.0 applied and `just preflight` green.
- [x] Workspace builds and passes `scripts/in-container just gate` (>= 90% coverage).
- [x] Public GitHub repository created and `main` pushed.
